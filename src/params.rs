//! Every gameplay number as a live parameter the watch can change ("set dogs chase speed to 12", or any wish
//! through the AI agent). Each former module constant is a function of the same name (`fn CHASE_SPEED() -> f32`)
//! that reads its value here (`get`), so a change takes effect at once (spawn-time numbers on the next spawn).
//! A new gameplay number: a `Def` row, an index constant and a `VALUES` entry here, and such a function in
//! its module. An id is `<module>_<constant>` (a range constant gives `_min` and `_max`), the meaning is the
//! constant's doc comment, the range 0 to 4 times the designed value (whole numbers stay whole).
//! The coarse settings players use most stay `tuning::Knob`s; these are the fine ones under them.

use std::sync::atomic::{AtomicU32, Ordering};

pub(crate) struct Def {
    pub(crate) id: &'static str,
    pub(crate) default: f32,
    pub(crate) lo: f32,
    pub(crate) hi: f32,
    pub(crate) whole: bool,
    pub(crate) meaning: &'static str,
}

pub(crate) const COUNT: usize = 278;

pub(crate) static DEFS: [Def; COUNT] = [
    Def {
        id: "dogs_grace",
        default: 30.0,
        lo: 0.0,
        hi: 120.0,
        whole: false,
        meaning: "No dogs this long after a (re)spawn or a new world.",
    },
    Def {
        id: "dogs_pet_every",
        default: 1.0,
        lo: 0.0,
        hi: 4.0,
        whole: false,
        meaning: "Pets: a missing pet joins every PET_EVERY s, one killed comes back after PET_RESPAWN s. A pet fights hostile creatures that hunt the player within PET_GUARD m, or any closer than PET_CLOSE m, and barks only at a hunting one within PET_BARK m. Above all it hunts the enemy the escort sends it at; otherwise it keeps the escort's post, PET_RING to 1.7 times that from the player and ahead of its moves (sweeping PET_PATROL rad/s), at the player's pace (silent paws unless the player runs); when the player stands, it stands at its post and looks around for threats (within PET_NEAR m of the player when its post is behind a wall). It runs at most PET_PACE times as fast as a dog, bites PET_BITE times as hard, and is brought back next to the player beyond PET_LEASH m.",
    },
    Def {
        id: "dogs_pet_respawn",
        default: 15.0,
        lo: 0.0,
        hi: 60.0,
        whole: false,
        meaning: "pet respawn",
    },
    Def {
        id: "dogs_pet_guard",
        default: 20.0,
        lo: 0.0,
        hi: 80.0,
        whole: false,
        meaning: "pet guard",
    },
    Def {
        id: "dogs_pet_close",
        default: 8.0,
        lo: 0.0,
        hi: 32.0,
        whole: false,
        meaning: "pet close",
    },
    Def {
        id: "dogs_pet_bark",
        default: 12.0,
        lo: 0.0,
        hi: 48.0,
        whole: false,
        meaning: "pet bark",
    },
    Def {
        id: "dogs_pet_near",
        default: 3.0,
        lo: 0.0,
        hi: 12.0,
        whole: false,
        meaning: "pet near",
    },
    Def {
        id: "dogs_pet_ring",
        default: 11.0,
        lo: 2.0,
        hi: 40.0,
        whole: false,
        meaning: "The pets' posts lie this far round the player (out to 1.7 times that).",
    },
    Def {
        id: "dogs_pet_patrol",
        default: 0.35,
        lo: 0.0,
        hi: 1.4,
        whole: false,
        meaning: "How fast the escort's posts sweep to and fro (rad/s).",
    },
    Def {
        id: "dogs_pet_pace",
        default: 1.25,
        lo: 0.0,
        hi: 5.0,
        whole: false,
        meaning: "pet pace",
    },
    Def {
        id: "dogs_pet_bite",
        default: 1.5,
        lo: 0.0,
        hi: 6.0,
        whole: false,
        meaning: "pet bite",
    },
    Def {
        id: "dogs_pet_leash",
        default: 70.0,
        lo: 0.0,
        hi: 180.0,
        whole: false,
        meaning: "pet leash",
    },
    Def {
        id: "dogs_pack_day_lo",
        default: 2.0,
        lo: 0.0,
        hi: 8.0,
        whole: true,
        meaning: "pack day",
    },
    Def {
        id: "dogs_pack_day_hi",
        default: 3.0,
        lo: 0.0,
        hi: 12.0,
        whole: true,
        meaning: "pack day",
    },
    Def {
        id: "dogs_pack_night_lo",
        default: 4.0,
        lo: 0.0,
        hi: 16.0,
        whole: true,
        meaning: "pack night",
    },
    Def {
        id: "dogs_pack_night_hi",
        default: 6.0,
        lo: 0.0,
        hi: 24.0,
        whole: true,
        meaning: "pack night",
    },
    Def {
        id: "dogs_health_lo",
        default: 40.0,
        lo: 0.0,
        hi: 160.0,
        whole: false,
        meaning: "Health range of a dog (times its strength factor and its night factor).",
    },
    Def {
        id: "dogs_health_hi",
        default: 110.0,
        lo: 0.0,
        hi: 440.0,
        whole: false,
        meaning: "Health range of a dog (times its strength factor and its night factor).",
    },
    Def {
        id: "dogs_spawn_every",
        default: 4.0,
        lo: 0.0,
        hi: 16.0,
        whole: false,
        meaning: "spawn every",
    },
    Def {
        id: "dogs_spawn_dist_lo",
        default: 45.0,
        lo: 0.0,
        hi: 180.0,
        whole: false,
        meaning: "spawn dist",
    },
    Def {
        id: "dogs_spawn_dist_hi",
        default: 80.0,
        lo: 0.0,
        hi: 320.0,
        whole: false,
        meaning: "spawn dist",
    },
    Def {
        id: "dogs_despawn_dist",
        default: 120.0,
        lo: 0.0,
        hi: 480.0,
        whole: false,
        meaning: "despawn dist",
    },
    Def {
        id: "dogs_wander_speed",
        default: 2.2,
        lo: 0.0,
        hi: 8.8,
        whole: false,
        meaning: "Speeds of an average dog (times its Traits::speed).",
    },
    Def {
        id: "dogs_chase_speed",
        default: 9.5,
        lo: 0.0,
        hi: 38.0,
        whole: false,
        meaning: "chase speed",
    },
    Def {
        id: "dogs_strength_lo",
        default: 0.5,
        lo: 0.0,
        hi: 2.0,
        whole: false,
        meaning: "Trait ranges: strength (bite damage factor, also the size), speed factor, smartness 0..1.",
    },
    Def {
        id: "dogs_strength_hi",
        default: 1.8,
        lo: 0.0,
        hi: 7.2,
        whole: false,
        meaning: "Trait ranges: strength (bite damage factor, also the size), speed factor, smartness 0..1.",
    },
    Def {
        id: "dogs_lose",
        default: 15.0,
        lo: 0.0,
        hi: 60.0,
        whole: false,
        meaning: "Without seeing or hearing the player or smelling a fresh crumb this long, a chasing dog gives up.",
    },
    Def {
        id: "dogs_scent",
        default: 60.0,
        lo: 0.0,
        hi: 240.0,
        whole: false,
        meaning: "A trail crumb can be smelled this long after the player left it.",
    },
    Def {
        id: "dogs_grid",
        default: 0.7,
        lo: 0.0,
        hi: 2.8,
        whole: false,
        meaning: "Path search: grid step, reach around the dog (and up and down), node budget, searches per frame (all dogs together); a path is dropped after PATH_MAX seconds and searched anew if still needed.",
    },
    Def {
        id: "dogs_search_radius",
        default: 32.0,
        lo: 0.0,
        hi: 128.0,
        whole: false,
        meaning: "search radius",
    },
    Def {
        id: "dogs_search_height",
        default: 70.0,
        lo: 0.0,
        hi: 280.0,
        whole: false,
        meaning: "Up and down: the deepest pit (32 m) and the roof of the highest tower (18 floors, 63 m).",
    },
    Def {
        id: "dogs_search_nodes",
        default: 8000.0,
        lo: 0.0,
        hi: 32000.0,
        whole: true,
        meaning: "search nodes",
    },
    Def {
        id: "dogs_greed",
        default: 1.5,
        lo: 0.0,
        hi: 6.0,
        whole: false,
        meaning: "Weight on the remaining-distance estimate (weighted A*: faster, paths a little longer).",
    },
    Def {
        id: "dogs_searches_per_frame",
        default: 1.0,
        lo: 0.0,
        hi: 4.0,
        whole: true,
        meaning: "searches per frame",
    },
    Def {
        id: "dogs_path_max",
        default: 10.0,
        lo: 0.0,
        hi: 40.0,
        whole: false,
        meaning: "path max",
    },
    Def {
        id: "dogs_idle_move",
        default: 0.5,
        lo: 0.0,
        hi: 2.0,
        whole: false,
        meaning: "Never stopping: wanting to move but staying within IDLE_MOVE m for IDLE_MAX s sends the dog on a random run; after IDLE_RELOCATE s, or FAILS failed searches in a row, it is put on a street RELOCATE_DIST from the player, out of sight.",
    },
    Def {
        id: "dogs_idle_max",
        default: 1.0,
        lo: 0.0,
        hi: 4.0,
        whole: false,
        meaning: "idle max",
    },
    Def {
        id: "dogs_idle_relocate",
        default: 4.0,
        lo: 0.0,
        hi: 16.0,
        whole: false,
        meaning: "idle relocate",
    },
    Def {
        id: "dogs_fails",
        default: 2.0,
        lo: 0.0,
        hi: 8.0,
        whole: true,
        meaning: "fails",
    },
    Def {
        id: "dogs_relocate_dist_lo",
        default: 30.0,
        lo: 0.0,
        hi: 120.0,
        whole: false,
        meaning: "relocate dist",
    },
    Def {
        id: "dogs_relocate_dist_hi",
        default: 70.0,
        lo: 0.0,
        hi: 280.0,
        whole: false,
        meaning: "relocate dist",
    },
    Def {
        id: "dogs_dead_end_gain",
        default: 3.0,
        lo: 0.0,
        hi: 12.0,
        whole: false,
        meaning: "A search that does not reach the target must get the dog this much closer (else it is a dead end); dead ends remembered per dog; how far a random run from a dead end goes (and at least EXPLORE_MIN).",
    },
    Def {
        id: "dogs_dead_ends",
        default: 4.0,
        lo: 0.0,
        hi: 16.0,
        whole: true,
        meaning: "dead ends",
    },
    Def {
        id: "dogs_explore_lo",
        default: 15.0,
        lo: 0.0,
        hi: 60.0,
        whole: false,
        meaning: "explore",
    },
    Def {
        id: "dogs_explore_hi",
        default: 30.0,
        lo: 0.0,
        hi: 120.0,
        whole: false,
        meaning: "explore",
    },
    Def {
        id: "dogs_explore_min",
        default: 6.0,
        lo: 0.0,
        hi: 24.0,
        whole: false,
        meaning: "explore min",
    },
    Def {
        id: "dogs_jump_bite",
        default: 2.4,
        lo: 0.0,
        hi: 9.6,
        whole: false,
        meaning: "How high above itself a dog bites a player hanging on a rope (it jumps); gnawing a rope through.",
    },
    Def {
        id: "dogs_rope_chew",
        default: 1.5,
        lo: 0.0,
        hi: 6.0,
        whole: false,
        meaning: "rope chew",
    },
    Def {
        id: "dogs_flank",
        default: 45.0,
        lo: 0.0,
        hi: 180.0,
        whole: false,
        meaning: "Surround: pack members run in at FLANK degrees apart (at most FLANK_MAX off the straight line), fully beyond FLANK_FAR m, straight within FLANK_NEAR m; beyond WEAVE_NEAR m they weave sideways (WEAVE times the smartness, at least 0.3).",
    },
    Def {
        id: "dogs_flank_max",
        default: 80.0,
        lo: 0.0,
        hi: 320.0,
        whole: false,
        meaning: "flank max",
    },
    Def {
        id: "dogs_flank_far",
        default: 14.0,
        lo: 0.0,
        hi: 56.0,
        whole: false,
        meaning: "flank far",
    },
    Def {
        id: "dogs_flank_near",
        default: 3.0,
        lo: 0.0,
        hi: 12.0,
        whole: false,
        meaning: "flank near",
    },
    Def {
        id: "dogs_weave",
        default: 0.8,
        lo: 0.0,
        hi: 3.2,
        whole: false,
        meaning: "weave",
    },
    Def {
        id: "dogs_weave_near",
        default: 4.0,
        lo: 0.0,
        hi: 16.0,
        whole: false,
        meaning: "weave near",
    },
    Def {
        id: "dogs_leap_range_lo",
        default: 2.0,
        lo: 0.0,
        hi: 8.0,
        whole: false,
        meaning: "Leap at the face: from LEAP_RANGE m (once per approach, half the time), at LEAP_SPEED with a LEAP_HEIGHT arc; the bite does LEAP_DAMAGE times the normal one; then LEAP_COOLDOWN s.",
    },
    Def {
        id: "dogs_leap_range_hi",
        default: 5.0,
        lo: 0.0,
        hi: 20.0,
        whole: false,
        meaning: "Leap at the face: from LEAP_RANGE m (once per approach, half the time), at LEAP_SPEED with a LEAP_HEIGHT arc; the bite does LEAP_DAMAGE times the normal one; then LEAP_COOLDOWN s.",
    },
    Def {
        id: "dogs_leap_speed",
        default: 15.0,
        lo: 0.0,
        hi: 60.0,
        whole: false,
        meaning: "leap speed",
    },
    Def {
        id: "dogs_leap_height",
        default: 1.0,
        lo: 0.0,
        hi: 4.0,
        whole: false,
        meaning: "leap height",
    },
    Def {
        id: "dogs_leap_damage",
        default: 1.5,
        lo: 0.0,
        hi: 6.0,
        whole: false,
        meaning: "leap damage",
    },
    Def {
        id: "dogs_leap_cooldown",
        default: 2.5,
        lo: 0.0,
        hi: 10.0,
        whole: false,
        meaning: "leap cooldown",
    },
    Def {
        id: "dogs_gather_spread",
        default: 8.0,
        lo: 0.0,
        hi: 32.0,
        whole: false,
        meaning: "Packs: a chasing pack spread wider than GATHER_SPREAD m with no dog within GATHER_NEAR m of the player gathers first (at most GATHER_MAX s); a lone dog joins a pack within JOIN_RANGE m, else stalks at STALK m.",
    },
    Def {
        id: "dogs_gather_near",
        default: 10.0,
        lo: 0.0,
        hi: 40.0,
        whole: false,
        meaning: "gather near",
    },
    Def {
        id: "dogs_join_range",
        default: 100.0,
        lo: 0.0,
        hi: 400.0,
        whole: false,
        meaning: "join range",
    },
    Def {
        id: "dogs_stalk_lo",
        default: 8.0,
        lo: 0.0,
        hi: 32.0,
        whole: false,
        meaning: "stalk",
    },
    Def {
        id: "dogs_stalk_hi",
        default: 12.0,
        lo: 0.0,
        hi: 48.0,
        whole: false,
        meaning: "stalk",
    },
    Def {
        id: "dogs_decide_every",
        default: 1.0,
        lo: 0.0,
        hi: 4.0,
        whole: false,
        meaning: "Pack brain: how often a pack decides, the bonus that keeps its current strategy, siege posts around the player, the decoy's distance, how far a retreat goes, the hunt fan-out.",
    },
    Def {
        id: "dogs_hysteresis",
        default: 0.1,
        lo: 0.0,
        hi: 1.0,
        whole: false,
        meaning: "hysteresis",
    },
    Def {
        id: "dogs_siege_radius",
        default: 12.0,
        lo: 0.0,
        hi: 48.0,
        whole: false,
        meaning: "siege radius",
    },
    Def {
        id: "dogs_decoy_dist",
        default: 8.0,
        lo: 0.0,
        hi: 32.0,
        whole: false,
        meaning: "decoy dist",
    },
    Def {
        id: "dogs_behind",
        default: 4.0,
        lo: 0.0,
        hi: 16.0,
        whole: false,
        meaning: "behind",
    },
    Def {
        id: "dogs_retreat_dist",
        default: 25.0,
        lo: 0.0,
        hi: 100.0,
        whole: false,
        meaning: "retreat dist",
    },
    Def {
        id: "dogs_fan",
        default: 6.0,
        lo: 0.0,
        hi: 24.0,
        whole: false,
        meaning: "fan",
    },
    Def {
        id: "dogs_stalker_quiet",
        default: 12.0,
        lo: 0.0,
        hi: 48.0,
        whole: false,
        meaning: "Stalkers: silent beyond STALKER_QUIET m, where they sneak at STALKER_SNEAK of the chase speed.",
    },
    Def {
        id: "dogs_stalker_sneak",
        default: 0.8,
        lo: 0.0,
        hi: 3.2,
        whole: false,
        meaning: "stalker sneak",
    },
    Def {
        id: "dogs_bark_every_lo",
        default: 2.0,
        lo: 0.0,
        hi: 8.0,
        whole: false,
        meaning: "Barks while chasing every this many seconds (random).",
    },
    Def {
        id: "dogs_bark_every_hi",
        default: 6.0,
        lo: 0.0,
        hi: 24.0,
        whole: false,
        meaning: "Barks while chasing every this many seconds (random).",
    },
    Def {
        id: "dogs_dog_sight",
        default: 1.6,
        lo: 0.0,
        hi: 6.4,
        whole: false,
        meaning: "Dogs see this much farther than strangers notice the player (Exposure), and never less than DOG_MIN_SIGHT m.",
    },
    Def {
        id: "dogs_dog_min_sight",
        default: 40.0,
        lo: 0.0,
        hi: 160.0,
        whole: false,
        meaning: "dog min sight",
    },
    Def {
        id: "dogs_jump_clear",
        default: 1.5,
        lo: 0.0,
        hi: 6.0,
        whole: false,
        meaning: "Jumps in a path (through a window, over a ledge or sill, down onto a lower roof): over obstacles below the line JUMP_CLEAR m above the dog, JUMP_DIST m far, landing up to JUMP_UP m higher or JUMP_DROP m lower; the leap flies at JUMP_SPEED with a JUMP_ARC m arc and costs JUMP_COST m extra in the search.",
    },
    Def {
        id: "dogs_jump_up",
        default: 1.2,
        lo: 0.0,
        hi: 4.8,
        whole: false,
        meaning: "jump up",
    },
    Def {
        id: "dogs_jump_drop",
        default: 4.5,
        lo: 0.0,
        hi: 18.0,
        whole: false,
        meaning: "jump drop",
    },
    Def {
        id: "dogs_jump_speed",
        default: 6.0,
        lo: 0.0,
        hi: 24.0,
        whole: false,
        meaning: "jump speed",
    },
    Def {
        id: "dogs_jump_arc",
        default: 1.9,
        lo: 0.0,
        hi: 7.6,
        whole: false,
        meaning: "jump arc",
    },
    Def {
        id: "dogs_jump_cost",
        default: 3.0,
        lo: 0.0,
        hi: 12.0,
        whole: false,
        meaning: "jump cost",
    },
    Def {
        id: "dogs_call_range",
        default: 90.0,
        lo: 0.0,
        hi: 360.0,
        whole: false,
        meaning: "A stranger's call about a noise reaches dogs within this distance of it.",
    },
    Def {
        id: "dogs_live",
        default: 0.5,
        lo: 0.0,
        hi: 2.0,
        whole: false,
        meaning: "Shared sightings: the exact place while seen and LIVE s after, the last-seen place up to MEMORY s; the path to the target is searched anew every GUIDE_REPLAN s or when it moved GUIDE_MOVE m.",
    },
    Def {
        id: "dogs_memory",
        default: 30.0,
        lo: 0.0,
        hi: 120.0,
        whole: false,
        meaning: "memory",
    },
    Def {
        id: "dogs_guide_replan",
        default: 2.0,
        lo: 0.0,
        hi: 8.0,
        whole: false,
        meaning: "guide replan",
    },
    Def {
        id: "dogs_guide_move",
        default: 3.0,
        lo: 0.0,
        hi: 12.0,
        whole: false,
        meaning: "guide move",
    },
    Def {
        id: "dogs_bite_range",
        default: 1.3,
        lo: 0.0,
        hi: 5.2,
        whole: false,
        meaning: "bite range",
    },
    Def {
        id: "dogs_bite_damage",
        default: 12.0,
        lo: 0.0,
        hi: 48.0,
        whole: false,
        meaning: "bite damage",
    },
    Def {
        id: "dogs_bite_every",
        default: 0.9,
        lo: 0.0,
        hi: 3.6,
        whole: false,
        meaning: "bite every",
    },
    Def {
        id: "dogs_step",
        default: 0.6,
        lo: 0.0,
        hi: 2.4,
        whole: false,
        meaning: "Highest step up and deepest drop a dog takes.",
    },
    Def {
        id: "dogs_drop",
        default: 3.0,
        lo: 0.0,
        hi: 12.0,
        whole: false,
        meaning: "drop",
    },
    Def {
        id: "dogs_eye",
        default: 0.6,
        lo: 0.0,
        hi: 2.4,
        whole: false,
        meaning: "Eye height of a dog, for its line of sight.",
    },
    Def {
        id: "dogs_sight_every",
        default: 0.2,
        lo: 0.0,
        hi: 1.0,
        whole: false,
        meaning: "sight every",
    },
    Def {
        id: "dogs_paw_stride_walk",
        default: 0.45,
        lo: 0.0,
        hi: 1.8,
        whole: false,
        meaning: "A paw sound every this many meters, walking and running.",
    },
    Def {
        id: "dogs_paw_stride_run",
        default: 0.8,
        lo: 0.0,
        hi: 3.2,
        whole: false,
        meaning: "paw stride run",
    },
    Def {
        id: "dogs_cohesion",
        default: 6.0,
        lo: 0.0,
        hi: 24.0,
        whole: false,
        meaning: "Pack: wander back toward the center beyond COHESION, keep SPACING from each other.",
    },
    Def {
        id: "dogs_spacing",
        default: 1.2,
        lo: 0.0,
        hi: 4.8,
        whole: false,
        meaning: "spacing",
    },
    Def {
        id: "dogs_crumb",
        default: 1.5,
        lo: 0.0,
        hi: 6.0,
        whole: false,
        meaning: "Trail: a crumb every CRUMB meters the player walks on the ground, at most CRUMBS kept; a dog picks up the trail at a visible crumb within PICKUP.",
    },
    Def {
        id: "dogs_crumbs",
        default: 600.0,
        lo: 0.0,
        hi: 2400.0,
        whole: true,
        meaning: "crumbs",
    },
    Def {
        id: "dogs_pickup",
        default: 30.0,
        lo: 0.0,
        hi: 120.0,
        whole: false,
        meaning: "pickup",
    },
    Def {
        id: "dogs_stuck_check",
        default: 1.5,
        lo: 0.0,
        hi: 6.0,
        whole: false,
        meaning: "Stuck: less than PROGRESS m closer to the target in STUCK_CHECK s.",
    },
    Def {
        id: "dogs_progress",
        default: 0.7,
        lo: 0.0,
        hi: 2.8,
        whole: false,
        meaning: "progress",
    },
    Def {
        id: "rivals_base_count",
        default: 4.0,
        lo: 0.0,
        hi: 16.0,
        whole: false,
        meaning: "Rivals around the player as designed (times the Rivals knob).",
    },
    Def {
        id: "rivals_spawn_every",
        default: 2.5,
        lo: 0.0,
        hi: 10.0,
        whole: false,
        meaning: "spawn every",
    },
    Def {
        id: "rivals_spawn_dist_lo",
        default: 50.0,
        lo: 0.0,
        hi: 200.0,
        whole: false,
        meaning: "spawn dist",
    },
    Def {
        id: "rivals_spawn_dist_hi",
        default: 95.0,
        lo: 0.0,
        hi: 380.0,
        whole: false,
        meaning: "spawn dist",
    },
    Def {
        id: "rivals_despawn_dist",
        default: 170.0,
        lo: 0.0,
        hi: 680.0,
        whole: false,
        meaning: "despawn dist",
    },
    Def {
        id: "rivals_hp",
        default: 100.0,
        lo: 0.0,
        hi: 400.0,
        whole: false,
        meaning: "Hit points as designed (times RivalHealth), healing after HEAL_AFTER s without damage.",
    },
    Def {
        id: "rivals_heal_after",
        default: 6.0,
        lo: 0.0,
        hi: 24.0,
        whole: false,
        meaning: "heal after",
    },
    Def {
        id: "rivals_heal_rate",
        default: 2.0,
        lo: 0.0,
        hi: 8.0,
        whole: false,
        meaning: "heal rate",
    },
    Def {
        id: "rivals_tall",
        default: 1.8,
        lo: 0.0,
        hi: 7.2,
        whole: false,
        meaning: "Body: height standing / crouched, half width, eye height, gun height.",
    },
    Def {
        id: "rivals_low",
        default: 1.15,
        lo: 0.0,
        hi: 4.6,
        whole: false,
        meaning: "low",
    },
    Def {
        id: "rivals_eye",
        default: 1.6,
        lo: 0.0,
        hi: 6.4,
        whole: false,
        meaning: "eye",
    },
    Def {
        id: "rivals_run",
        default: 6.0,
        lo: 0.0,
        hi: 24.0,
        whole: false,
        meaning: "Speeds (m/s, times the trait and RivalSpeed): run, sneak, along a rope, jumps along a path.",
    },
    Def {
        id: "rivals_sneak",
        default: 2.4,
        lo: 0.0,
        hi: 9.6,
        whole: false,
        meaning: "sneak",
    },
    Def {
        id: "rivals_rope_speed",
        default: 5.0,
        lo: 0.0,
        hi: 20.0,
        whole: false,
        meaning: "rope speed",
    },
    Def {
        id: "rivals_jump_speed",
        default: 6.0,
        lo: 0.0,
        hi: 24.0,
        whole: false,
        meaning: "jump speed",
    },
    Def {
        id: "rivals_think",
        default: 0.4,
        lo: 0.0,
        hi: 1.6,
        whole: false,
        meaning: "How often a rival decides (s), and its perception range: the player within the Exposure times this (at least MIN_SIGHT), creatures and rivals within SIGHT (less at night).",
    },
    Def {
        id: "rivals_sight_factor",
        default: 1.8,
        lo: 0.0,
        hi: 7.2,
        whole: false,
        meaning: "sight factor",
    },
    Def {
        id: "rivals_min_sight",
        default: 35.0,
        lo: 0.0,
        hi: 140.0,
        whole: false,
        meaning: "min sight",
    },
    Def {
        id: "rivals_sight",
        default: 60.0,
        lo: 0.0,
        hi: 240.0,
        whole: false,
        meaning: "sight",
    },
    Def {
        id: "rivals_night_sight",
        default: 30.0,
        lo: 0.0,
        hi: 120.0,
        whole: false,
        meaning: "night sight",
    },
    Def {
        id: "rivals_hide_shoot",
        default: 20.0,
        lo: 0.0,
        hi: 80.0,
        whole: false,
        meaning: "Hiding at night: shoots only what comes this close.",
    },
    Def {
        id: "rivals_flee_hp",
        default: 0.35,
        lo: 0.0,
        hi: 1.4,
        whole: false,
        meaning: "Fleeing below this health share.",
    },
    Def {
        id: "rivals_reload",
        default: 2.0,
        lo: 0.0,
        hi: 8.0,
        whole: false,
        meaning: "reload",
    },
    Def {
        id: "rivals_fire_gap_lo",
        default: 0.55,
        lo: 0.0,
        hi: 2.2,
        whole: false,
        meaning: "fire gap",
    },
    Def {
        id: "rivals_fire_gap_hi",
        default: 0.95,
        lo: 0.0,
        hi: 3.8,
        whole: false,
        meaning: "fire gap",
    },
    Def {
        id: "rivals_react_lo",
        default: 0.35,
        lo: 0.0,
        hi: 1.4,
        whole: false,
        meaning: "react",
    },
    Def {
        id: "rivals_react_hi",
        default: 0.9,
        lo: 0.0,
        hi: 3.6,
        whole: false,
        meaning: "react",
    },
    Def {
        id: "rivals_range",
        default: 70.0,
        lo: 0.0,
        hi: 280.0,
        whole: false,
        meaning: "range",
    },
    Def {
        id: "rivals_damage",
        default: 9.0,
        lo: 0.0,
        hi: 36.0,
        whole: false,
        meaning: "damage",
    },
    Def {
        id: "rivals_creature_damage",
        default: 25.0,
        lo: 0.0,
        hi: 100.0,
        whole: false,
        meaning: "creature damage",
    },
    Def {
        id: "rivals_grace",
        default: 15.0,
        lo: 0.0,
        hi: 60.0,
        whole: false,
        meaning: "No shots at the player this long after a (re)spawn.",
    },
    Def {
        id: "rivals_stuck_time",
        default: 2.0,
        lo: 0.0,
        hi: 8.0,
        whole: false,
        meaning: "Stuck: moved less than STUCK_MOVE in STUCK_TIME while wanting to move.",
    },
    Def {
        id: "rivals_stuck_move",
        default: 0.5,
        lo: 0.0,
        hi: 2.0,
        whole: false,
        meaning: "stuck move",
    },
    Def {
        id: "rivals_rope_range",
        default: 60.0,
        lo: 0.0,
        hi: 240.0,
        whole: false,
        meaning: "Rope: how far it is thrown, and how much higher the goal must be (or how far the path falls short).",
    },
    Def {
        id: "rivals_rope_up",
        default: 2.5,
        lo: 0.0,
        hi: 10.0,
        whole: false,
        meaning: "rope up",
    },
    Def {
        id: "rivals_squad_range",
        default: 150.0,
        lo: 0.0,
        hi: 600.0,
        whole: false,
        meaning: "Squad: rivals within this distance of the player team up; the ring closes from RING.0 to RING.1 at CLOSE_IN m/s; knowledge of the player's place is shared for MEMORY s.",
    },
    Def {
        id: "rivals_ring_lo",
        default: 18.0,
        lo: 0.0,
        hi: 72.0,
        whole: false,
        meaning: "ring",
    },
    Def {
        id: "rivals_ring_hi",
        default: 9.0,
        lo: 0.0,
        hi: 36.0,
        whole: false,
        meaning: "ring",
    },
    Def {
        id: "rivals_close_in",
        default: 0.6,
        lo: 0.0,
        hi: 2.4,
        whole: false,
        meaning: "close in",
    },
    Def {
        id: "rivals_memory",
        default: 25.0,
        lo: 0.0,
        hi: 100.0,
        whole: false,
        meaning: "memory",
    },
    Def {
        id: "rivals_breach_roof",
        default: 8.0,
        lo: 0.0,
        hi: 32.0,
        whole: false,
        meaning: "breach roof",
    },
    Def {
        id: "rivals_cover_near",
        default: 8.0,
        lo: 0.0,
        hi: 32.0,
        whole: false,
        meaning: "A cover spot this near a wanted place is used instead of it.",
    },
    Def {
        id: "rivals_body_time",
        default: 25.0,
        lo: 0.0,
        hi: 100.0,
        whole: false,
        meaning: "Bodies lie this long; the player takes their artifacts within LOOT.",
    },
    Def {
        id: "rivals_loot",
        default: 2.0,
        lo: 0.0,
        hi: 8.0,
        whole: false,
        meaning: "loot",
    },
    Def {
        id: "rivals_tracer",
        default: 0.07,
        lo: 0.0,
        hi: 1.0,
        whole: false,
        meaning: "Tracer life.",
    },
    Def {
        id: "player_radius",
        default: 0.35,
        lo: 0.0,
        hi: 1.4,
        whole: false,
        meaning: "radius",
    },
    Def {
        id: "player_stand",
        default: 1.8,
        lo: 0.0,
        hi: 7.2,
        whole: false,
        meaning: "stand",
    },
    Def {
        id: "player_crouch",
        default: 0.9,
        lo: 0.0,
        hi: 3.6,
        whole: false,
        meaning: "Crouched body height; a window opening is 1.3 m high.",
    },
    Def {
        id: "player_eye_drop",
        default: 0.15,
        lo: 0.0,
        hi: 1.0,
        whole: false,
        meaning: "Eye below the top of the body.",
    },
    Def {
        id: "player_run",
        default: 12.0,
        lo: 0.0,
        hi: 48.0,
        whole: false,
        meaning: "run",
    },
    Def {
        id: "player_walk",
        default: 3.0,
        lo: 0.0,
        hi: 12.0,
        whole: false,
        meaning: "walk",
    },
    Def {
        id: "player_crawl",
        default: 2.0,
        lo: 0.0,
        hi: 8.0,
        whole: false,
        meaning: "crawl",
    },
    Def {
        id: "player_brake",
        default: 48.0,
        lo: 0.0,
        hi: 192.0,
        whole: false,
        meaning: "On the ground a held direction sets the speed at once (a new direction cancels the old motion, so quick left/right taps react instantly); with no key held the body glides to a stop at this braking (full run: about 0.25 s and 1.5 m).",
    },
    Def {
        id: "player_air_accel",
        default: 4.0,
        lo: 0.0,
        hi: 16.0,
        whole: false,
        meaning: "Little air control: a jump keeps the speed it took off with.",
    },
    Def {
        id: "player_jump",
        default: 7.5,
        lo: 0.0,
        hi: 30.0,
        whole: false,
        meaning: "Short, heavy jump: apex 0.94 m, 0.5 s in the air. Enough for a crouched body to reach a 1.0 m window sill with the air step-up (feet above sill - STEP).",
    },
    Def {
        id: "player_crouch_jump",
        default: 8.2,
        lo: 0.0,
        hi: 32.8,
        whole: false,
        meaning: "Crouched (Ctrl held) the jump is higher: apex 1.12 m, so with the air step-up the feet reach a 1.5 m terrace ledge (1.5 - STEP = 0.95 m), and the crouched body still fits a window (sill 1.0 + 1.12 + 0.9 < 2.3).",
    },
    Def {
        id: "player_gravity",
        default: 30.0,
        lo: 0.0,
        hi: 120.0,
        whole: false,
        meaning: "gravity",
    },
    Def {
        id: "player_jump_grace",
        default: 0.12,
        lo: 0.0,
        hi: 1.0,
        whole: false,
        meaning: "A jump still works this long after leaving the ground (coyote time), and a press this long before landing is kept until the landing (jump buffer); jumping while running at full speed stays reliable.",
    },
    Def {
        id: "player_max_fall",
        default: 50.0,
        lo: 0.0,
        hi: 200.0,
        whole: false,
        meaning: "max fall",
    },
    Def {
        id: "player_step",
        default: 0.55,
        lo: 0.0,
        hi: 2.2,
        whole: false,
        meaning: "Highest ledge stepped onto without jumping (a stair step is 0.25).",
    },
    Def {
        id: "player_sensitivity",
        default: 0.0006,
        lo: 0.0,
        hi: 1.0,
        whole: false,
        meaning: "sensitivity",
    },
    Def {
        id: "player_max_substep",
        default: 0.15,
        lo: 0.0,
        hi: 1.0,
        whole: false,
        meaning: "Longest move per collision substep, below the thinnest slab (0.2) to avoid tunneling.",
    },
    Def {
        id: "player_hang",
        default: 1.9,
        lo: 0.0,
        hi: 7.6,
        whole: false,
        meaning: "Hands above the feet while hanging on a rope; speed along a rope.",
    },
    Def {
        id: "player_rope_speed",
        default: 5.0,
        lo: 0.0,
        hi: 20.0,
        whole: false,
        meaning: "rope speed",
    },
    Def {
        id: "player_safe_fall",
        default: 13.0,
        lo: 0.0,
        hi: 52.0,
        whole: false,
        meaning: "Landing faster than this hurts, FALL_DAMAGE per m/s above it (a 1-story drop is ~14.5 m/s).",
    },
    Def {
        id: "player_fall_damage",
        default: 7.0,
        lo: 0.0,
        hi: 28.0,
        whole: false,
        meaning: "fall damage",
    },
    Def {
        id: "weapon_pistol_damage",
        default: 25.0,
        lo: 0.0,
        hi: 100.0,
        whole: false,
        meaning: "Hit points a pistol bullet takes (a stranger has 60, a dog about 20-175).",
    },
    Def {
        id: "weapon_fire_gap",
        default: 0.12,
        lo: 0.0,
        hi: 1.0,
        whole: false,
        meaning: "Shortest time between two shots, and the time a reload takes.",
    },
    Def {
        id: "weapon_reload_time",
        default: 1.3,
        lo: 0.0,
        hi: 5.2,
        whole: false,
        meaning: "reload time",
    },
    Def {
        id: "weapon_spread_still",
        default: 0.3,
        lo: 0.0,
        hi: 1.2,
        whole: false,
        meaning: "Spread: cone radius in degrees by movement, times a factor for the shot's place in a quick series (1st, 2nd, 3rd, later). The series count drops by one every STREAK_COOL seconds without a shot.",
    },
    Def {
        id: "weapon_spread_walk",
        default: 1.2,
        lo: 0.0,
        hi: 4.8,
        whole: false,
        meaning: "spread walk",
    },
    Def {
        id: "weapon_spread_run",
        default: 3.5,
        lo: 0.0,
        hi: 14.0,
        whole: false,
        meaning: "spread run",
    },
    Def {
        id: "weapon_spread_air",
        default: 5.0,
        lo: 0.0,
        hi: 20.0,
        whole: false,
        meaning: "spread air",
    },
    Def {
        id: "weapon_streak_cool",
        default: 0.35,
        lo: 0.0,
        hi: 1.4,
        whole: false,
        meaning: "streak cool",
    },
    Def {
        id: "weapon_range",
        default: 150.0,
        lo: 0.0,
        hi: 600.0,
        whole: false,
        meaning: "Longest shot.",
    },
    Def {
        id: "weapon_mark_life",
        default: 60.0,
        lo: 0.0,
        hi: 240.0,
        whole: false,
        meaning: "Bullet marks last this long (the last MARK_FADE seconds they shrink away); at most MAX_MARKS exist.",
    },
    Def {
        id: "weapon_mark_fade",
        default: 3.0,
        lo: 0.0,
        hi: 12.0,
        whole: false,
        meaning: "mark fade",
    },
    Def {
        id: "weapon_max_marks",
        default: 300.0,
        lo: 0.0,
        hi: 1200.0,
        whole: true,
        meaning: "max marks",
    },
    Def {
        id: "weapon_mark_size",
        default: 0.07,
        lo: 0.0,
        hi: 1.0,
        whole: false,
        meaning: "mark size",
    },
    Def {
        id: "weapon_sparks",
        default: 9.0,
        lo: 0.0,
        hi: 36.0,
        whole: true,
        meaning: "Sparks per hit and their life.",
    },
    Def {
        id: "weapon_spark_life",
        default: 0.35,
        lo: 0.0,
        hi: 1.4,
        whole: false,
        meaning: "spark life",
    },
    Def {
        id: "weapon_flash",
        default: 0.05,
        lo: 0.0,
        hi: 1.0,
        whole: false,
        meaning: "Muzzle flash time.",
    },
    Def {
        id: "weapon_tick_len",
        default: 9.0,
        lo: 0.0,
        hi: 36.0,
        whole: false,
        meaning: "Crosshair tick length and thickness, and the smallest gap, in logical pixels.",
    },
    Def {
        id: "weapon_tick_w",
        default: 2.0,
        lo: 0.0,
        hi: 8.0,
        whole: false,
        meaning: "tick w",
    },
    Def {
        id: "weapon_min_gap",
        default: 3.0,
        lo: 0.0,
        hi: 12.0,
        whole: false,
        meaning: "min gap",
    },
    Def {
        id: "watchers_max_active",
        default: 5.0,
        lo: 0.0,
        hi: 20.0,
        whole: true,
        meaning: "Strangers around the player at most, and how often the director tries to bring a new one.",
    },
    Def {
        id: "watchers_spawn_every_lo",
        default: 1.5,
        lo: 0.0,
        hi: 6.0,
        whole: false,
        meaning: "spawn every",
    },
    Def {
        id: "watchers_spawn_every_hi",
        default: 4.0,
        lo: 0.0,
        hi: 16.0,
        whole: false,
        meaning: "spawn every",
    },
    Def {
        id: "watchers_spawn_dist_lo",
        default: 18.0,
        lo: 0.0,
        hi: 72.0,
        whole: false,
        meaning: "Distance range from the player for a new stranger's spot.",
    },
    Def {
        id: "watchers_spawn_dist_hi",
        default: 80.0,
        lo: 0.0,
        hi: 320.0,
        whole: false,
        meaning: "Distance range from the player for a new stranger's spot.",
    },
    Def {
        id: "watchers_flee",
        default: 16.0,
        lo: 0.0,
        hi: 64.0,
        whole: false,
        meaning: "Closer than this it goes back into cover; closer than CATCH it ducks at once.",
    },
    Def {
        id: "watchers_catch",
        default: 3.0,
        lo: 0.0,
        hi: 12.0,
        whole: false,
        meaning: "catch",
    },
    Def {
        id: "watchers_react_lo",
        default: 0.4,
        lo: 0.0,
        hi: 1.6,
        whole: false,
        meaning: "Seen this long (random in the range) and it goes back.",
    },
    Def {
        id: "watchers_react_hi",
        default: 1.2,
        lo: 0.0,
        hi: 4.8,
        whole: false,
        meaning: "Seen this long (random in the range) and it goes back.",
    },
    Def {
        id: "watchers_linger_lo",
        default: 5.0,
        lo: 0.0,
        hi: 20.0,
        whole: false,
        meaning: "Watches at most this long (random) before going back on its own.",
    },
    Def {
        id: "watchers_linger_hi",
        default: 14.0,
        lo: 0.0,
        hi: 56.0,
        whole: false,
        meaning: "Watches at most this long (random) before going back on its own.",
    },
    Def {
        id: "watchers_creep_speed",
        default: 1.6,
        lo: 0.0,
        hi: 6.4,
        whole: false,
        meaning: "Creeping out, going back.",
    },
    Def {
        id: "watchers_run_speed",
        default: 8.0,
        lo: 0.0,
        hi: 32.0,
        whole: false,
        meaning: "run speed",
    },
    Def {
        id: "watchers_cover_grace",
        default: 0.4,
        lo: 0.0,
        hi: 1.6,
        whole: false,
        meaning: "In cover but still in view this long: it ducks.",
    },
    Def {
        id: "watchers_duck_time",
        default: 0.35,
        lo: 0.0,
        hi: 1.4,
        whole: false,
        meaning: "duck time",
    },
    Def {
        id: "watchers_see_dist",
        default: 120.0,
        lo: 0.0,
        hi: 480.0,
        whole: false,
        meaning: "Beyond this distance it is too small to count as seen by the player.",
    },
    Def {
        id: "watchers_stranger_hp",
        default: 60.0,
        lo: 0.0,
        hi: 240.0,
        whole: false,
        meaning: "Hit points (a pistol hit does weapon::PISTOL_DAMAGE).",
    },
    Def {
        id: "watchers_aware_time",
        default: 4.0,
        lo: 0.0,
        hi: 16.0,
        whole: false,
        meaning: "A stranger that noticed the player stays alerted this long.",
    },
    Def {
        id: "watchers_head",
        default: 2.3,
        lo: 0.0,
        hi: 9.2,
        whole: false,
        meaning: "Head height above the feet, the target of lines of sight.",
    },
    Def {
        id: "watchers_fall",
        default: 0.6,
        lo: 0.0,
        hi: 2.4,
        whole: false,
        meaning: "Death: falling over takes FALL, then it lies until LIE, then sinks into the ground until SINK.",
    },
    Def {
        id: "watchers_lie",
        default: 2.0,
        lo: 0.0,
        hi: 8.0,
        whole: false,
        meaning: "lie",
    },
    Def {
        id: "watchers_sink",
        default: 4.0,
        lo: 0.0,
        hi: 16.0,
        whole: false,
        meaning: "sink",
    },
    Def {
        id: "lightsticks_gravity",
        default: 18.0,
        lo: 0.0,
        hi: 72.0,
        whole: false,
        meaning: "gravity",
    },
    Def {
        id: "lightsticks_life",
        default: 300.0,
        lo: 0.0,
        hi: 1200.0,
        whole: false,
        meaning: "life",
    },
    Def {
        id: "lightsticks_fade",
        default: 10.0,
        lo: 0.0,
        hi: 40.0,
        whole: false,
        meaning: "fade",
    },
    Def {
        id: "lightsticks_max",
        default: 10.0,
        lo: 0.0,
        hi: 40.0,
        whole: true,
        meaning: "max",
    },
    Def {
        id: "lightsticks_lumens",
        default: 1200000.0,
        lo: 0.0,
        hi: 4800000.0,
        whole: false,
        meaning: "lumens",
    },
    Def {
        id: "lightsticks_range",
        default: 57.0,
        lo: 0.0,
        hi: 228.0,
        whole: false,
        meaning: "range",
    },
    Def {
        id: "lightsticks_length",
        default: 0.16,
        lo: 0.0,
        hi: 1.0,
        whole: false,
        meaning: "length",
    },
    Def {
        id: "optic_start_zoom",
        default: 10.0,
        lo: 0.0,
        hi: 40.0,
        whole: false,
        meaning: "start zoom",
    },
    Def {
        id: "optic_min_zoom",
        default: 2.0,
        lo: 0.0,
        hi: 8.0,
        whole: false,
        meaning: "min zoom",
    },
    Def {
        id: "optic_max_zoom",
        default: 30.0,
        lo: 0.0,
        hi: 120.0,
        whole: false,
        meaning: "max zoom",
    },
    Def {
        id: "optic_zoom_step",
        default: 1.15,
        lo: 0.0,
        hi: 4.6,
        whole: false,
        meaning: "Zoom factor per wheel notch (a touchpad's pixels count as PIXELS_PER_NOTCH per notch).",
    },
    Def {
        id: "optic_pixels_per_notch",
        default: 40.0,
        lo: 0.0,
        hi: 160.0,
        whole: false,
        meaning: "pixels per notch",
    },
    Def {
        id: "optic_zoom_rate",
        default: 12.0,
        lo: 0.0,
        hi: 48.0,
        whole: false,
        meaning: "How fast the zoom follows its target: the remaining (logarithmic) distance shrinks by e every 1/RATE s.",
    },
    Def {
        id: "optic_size",
        default: 1024.0,
        lo: 0.0,
        hi: 4096.0,
        whole: true,
        meaning: "Size of the generated reticle texture in pixels; the lens radius as a share of it.",
    },
    Def {
        id: "optic_lens",
        default: 0.48,
        lo: 0.0,
        hi: 1.92,
        whole: false,
        meaning: "lens",
    },
    Def {
        id: "daylight_day_seconds",
        default: 1200.0,
        lo: 0.0,
        hi: 4800.0,
        whole: false,
        meaning: "Real seconds for a full day.",
    },
    Def {
        id: "daylight_sun_lux",
        default: 8000.0,
        lo: 0.0,
        hi: 32000.0,
        whole: false,
        meaning: "sun lux",
    },
    Def {
        id: "daylight_moon_lux",
        default: 350.0,
        lo: 0.0,
        hi: 1400.0,
        whole: false,
        meaning: "moon lux",
    },
    Def {
        id: "daylight_day_ambient",
        default: 300.0,
        lo: 0.0,
        hi: 1200.0,
        whole: false,
        meaning: "day ambient",
    },
    Def {
        id: "daylight_night_ambient",
        default: 25.0,
        lo: 0.0,
        hi: 100.0,
        whole: false,
        meaning: "night ambient",
    },
    Def {
        id: "daylight_disc_distance",
        default: 400.0,
        lo: 0.0,
        hi: 1600.0,
        whole: false,
        meaning: "How far the sun and moon discs sit from the camera (inside the 1000 m far plane, beyond the clouds).",
    },
    Def {
        id: "daylight_sun_radius",
        default: 9.0,
        lo: 0.0,
        hi: 36.0,
        whole: false,
        meaning: "sun radius",
    },
    Def {
        id: "daylight_moon_radius",
        default: 7.0,
        lo: 0.0,
        hi: 28.0,
        whole: false,
        meaning: "moon radius",
    },
    Def {
        id: "cars_chance",
        default: 0.3,
        lo: 0.0,
        hi: 1.2,
        whole: false,
        meaning: "Share of new chunks that get a car: cars are rare.",
    },
    Def {
        id: "cars_lane",
        default: 1.2,
        lo: 0.0,
        hi: 4.8,
        whole: false,
        meaning: "Lane center distance from the street center line; a car is 1.8 m wide, so it stays clear of the terrace stairs that reach 1.6 m into the street from the block edge.",
    },
    Def {
        id: "cars_length",
        default: 4.2,
        lo: 0.0,
        hi: 16.8,
        whole: false,
        meaning: "length",
    },
    Def {
        id: "cars_width",
        default: 1.8,
        lo: 0.0,
        hi: 7.2,
        whole: false,
        meaning: "width",
    },
    Def {
        id: "cars_height",
        default: 1.6,
        lo: 0.0,
        hi: 6.4,
        whole: false,
        meaning: "height",
    },
    Def {
        id: "cars_accel",
        default: 5.0,
        lo: 0.0,
        hi: 20.0,
        whole: false,
        meaning: "accel",
    },
    Def {
        id: "cars_brake",
        default: 18.0,
        lo: 0.0,
        hi: 72.0,
        whole: false,
        meaning: "brake",
    },
    Def {
        id: "cars_look_ahead",
        default: 10.0,
        lo: 0.0,
        hi: 40.0,
        whole: false,
        meaning: "Distance ahead in which the player makes a car stop.",
    },
    Def {
        id: "sound_spatial_scale",
        default: 0.12,
        lo: 0.0,
        hi: 1.0,
        whole: false,
        meaning: "spatial scale",
    },
    Def {
        id: "sound_stride_walk",
        default: 0.8,
        lo: 0.0,
        hi: 3.2,
        whole: false,
        meaning: "Stride length by gait: a step sound every this many meters walked.",
    },
    Def {
        id: "sound_stride_run",
        default: 1.9,
        lo: 0.0,
        hi: 7.6,
        whole: false,
        meaning: "stride run",
    },
    Def {
        id: "sound_hear_crouch",
        default: 1.5,
        lo: 0.0,
        hi: 6.0,
        whole: false,
        meaning: "How far the player's sounds carry: steps crouched, walking, running, a landing, a shot.",
    },
    Def {
        id: "sound_hear_walk",
        default: 4.0,
        lo: 0.0,
        hi: 16.0,
        whole: false,
        meaning: "hear walk",
    },
    Def {
        id: "sound_hear_run",
        default: 22.0,
        lo: 0.0,
        hi: 88.0,
        whole: false,
        meaning: "hear run",
    },
    Def {
        id: "sound_hear_land",
        default: 14.0,
        lo: 0.0,
        hi: 56.0,
        whole: false,
        meaning: "hear land",
    },
    Def {
        id: "sound_hear_shot",
        default: 90.0,
        lo: 0.0,
        hi: 360.0,
        whole: false,
        meaning: "hear shot",
    },
    Def {
        id: "flashlight_day_range",
        default: 25.0,
        lo: 0.0,
        hi: 100.0,
        whole: false,
        meaning: "day range",
    },
    Def {
        id: "flashlight_night_range",
        default: 12.0,
        lo: 0.0,
        hi: 48.0,
        whole: false,
        meaning: "night range",
    },
    Def {
        id: "flashlight_light_range",
        default: 70.0,
        lo: 0.0,
        hi: 280.0,
        whole: false,
        meaning: "light range",
    },
    Def {
        id: "flashlight_rope_range",
        default: 60.0,
        lo: 0.0,
        hi: 240.0,
        whole: false,
        meaning: "rope range",
    },
    Def {
        id: "flashlight_lumens",
        default: 4000000.0,
        lo: 0.0,
        hi: 16000000.0,
        whole: false,
        meaning: "lumens",
    },
    Def {
        id: "health_regen",
        default: 0.5,
        lo: 0.0,
        hi: 2.0,
        whole: false,
        meaning: "regen",
    },
    Def {
        id: "health_regen_after",
        default: 8.0,
        lo: 0.0,
        hi: 32.0,
        whole: false,
        meaning: "regen after",
    },
    Def {
        id: "health_dead_time",
        default: 3.0,
        lo: 0.0,
        hi: 12.0,
        whole: false,
        meaning: "dead time",
    },
    Def {
        id: "health_bar_w",
        default: 180.0,
        lo: 0.0,
        hi: 720.0,
        whole: false,
        meaning: "bar w",
    },
    Def {
        id: "director_window",
        default: 180.0,
        lo: 0.0,
        hi: 720.0,
        whole: false,
        meaning: "The profile's memory: values decay by e every this many seconds (about the last 3 minutes count).",
    },
    Def {
        id: "director_every",
        default: 45.0,
        lo: 0.0,
        hi: 180.0,
        whole: false,
        meaning: "How often the director decides, the first decision after WARMUP s, and how long it waits for the AI.",
    },
    Def {
        id: "director_warmup",
        default: 60.0,
        lo: 0.0,
        hi: 240.0,
        whole: false,
        meaning: "warmup",
    },
    Def {
        id: "director_ai_wait",
        default: 60.0,
        lo: 0.0,
        hi: 240.0,
        whole: false,
        meaning: "ai wait",
    },
    Def {
        id: "artifacts_pick",
        default: 1.4,
        lo: 0.0,
        hi: 5.6,
        whole: false,
        meaning: "pick",
    },
    Def {
        id: "artifacts_light_range",
        default: 45.0,
        lo: 0.0,
        hi: 180.0,
        whole: false,
        meaning: "light range",
    },
    Def {
        id: "artifacts_lumens",
        default: 60000.0,
        lo: 0.0,
        hi: 240000.0,
        whole: false,
        meaning: "lumens",
    },
    Def {
        id: "ropes_range",
        default: 60.0,
        lo: 0.0,
        hi: 240.0,
        whole: false,
        meaning: "range",
    },
    Def {
        id: "ropes_min_length",
        default: 3.0,
        lo: 0.0,
        hi: 12.0,
        whole: false,
        meaning: "Shortest rope worth throwing.",
    },
    Def {
        id: "clouds_range",
        default: 320.0,
        lo: 0.0,
        hi: 1280.0,
        whole: false,
        meaning: "Horizontal distance from the player within which clouds live.",
    },
    Def {
        id: "dogs_mini_size",
        default: 0.3,
        lo: 0.05,
        hi: 1.0,
        whole: false,
        meaning: "At or below this size a creature is mini: any hit kills it, MINI_SWARM of them kill in MINI_KILL s.",
    },
    Def {
        id: "dogs_huge_size",
        default: 3.0,
        lo: 1.0,
        hi: 30.0,
        whole: false,
        meaning: "At or above this size a creature is huge: HUGE_HEALTH times the health, one bite kills.",
    },
    Def {
        id: "dogs_size_speed",
        default: 0.5,
        lo: 0.0,
        hi: 2.0,
        whole: false,
        meaning: "How much a creature's size slows it: speed × bulk^-SIZE_SPEED (small ones fast, big ones slow; 0.35 to 3 times; 0 = size does not matter).",
    },
    Def {
        id: "dogs_solo_size",
        default: 4.0,
        lo: 0.0,
        hi: 30.0,
        whole: false,
        meaning: "At or above this size a creature comes alone; packs are divided by size (0 = as designed).",
    },
    Def {
        id: "dogs_huge_health",
        default: 10.0,
        lo: 1.0,
        hi: 40.0,
        whole: false,
        meaning: "Health factor of a huge creature.",
    },
    Def {
        id: "dogs_mini_health",
        default: 0.004,
        lo: 0.001,
        hi: 1.0,
        whole: false,
        meaning: "Health factor of a mini creature (any hit kills).",
    },
    Def {
        id: "dogs_mini_swarm",
        default: 30.0,
        lo: 1.0,
        hi: 100.0,
        whole: true,
        meaning: "Biggest swarm of mini creatures; that many kill the player in MINI_KILL s.",
    },
    Def {
        id: "dogs_mini_kill",
        default: 60.0,
        lo: 5.0,
        hi: 600.0,
        whole: false,
        meaning: "Seconds a full swarm of mini creatures needs to kill the player.",
    },
];

pub(crate) const DOGS_GRACE: usize = 0;
pub(crate) const DOGS_PET_EVERY: usize = 1;
pub(crate) const DOGS_PET_RESPAWN: usize = 2;
pub(crate) const DOGS_PET_GUARD: usize = 3;
pub(crate) const DOGS_PET_CLOSE: usize = 4;
pub(crate) const DOGS_PET_BARK: usize = 5;
pub(crate) const DOGS_PET_NEAR: usize = 6;
pub(crate) const DOGS_PET_RING: usize = 7;
pub(crate) const DOGS_PET_PATROL: usize = 8;
pub(crate) const DOGS_PET_PACE: usize = 9;
pub(crate) const DOGS_PET_BITE: usize = 10;
pub(crate) const DOGS_PET_LEASH: usize = 11;
pub(crate) const DOGS_PACK_DAY_LO: usize = 12;
pub(crate) const DOGS_PACK_DAY_HI: usize = 13;
pub(crate) const DOGS_PACK_NIGHT_LO: usize = 14;
pub(crate) const DOGS_PACK_NIGHT_HI: usize = 15;
pub(crate) const DOGS_HEALTH_LO: usize = 16;
pub(crate) const DOGS_HEALTH_HI: usize = 17;
pub(crate) const DOGS_SPAWN_EVERY: usize = 18;
pub(crate) const DOGS_SPAWN_DIST_LO: usize = 19;
pub(crate) const DOGS_SPAWN_DIST_HI: usize = 20;
pub(crate) const DOGS_DESPAWN_DIST: usize = 21;
pub(crate) const DOGS_WANDER_SPEED: usize = 22;
pub(crate) const DOGS_CHASE_SPEED: usize = 23;
pub(crate) const DOGS_STRENGTH_LO: usize = 24;
pub(crate) const DOGS_STRENGTH_HI: usize = 25;
pub(crate) const DOGS_LOSE: usize = 26;
pub(crate) const DOGS_SCENT: usize = 27;
pub(crate) const DOGS_GRID: usize = 28;
pub(crate) const DOGS_SEARCH_RADIUS: usize = 29;
pub(crate) const DOGS_SEARCH_HEIGHT: usize = 30;
pub(crate) const DOGS_SEARCH_NODES: usize = 31;
pub(crate) const DOGS_GREED: usize = 32;
pub(crate) const DOGS_SEARCHES_PER_FRAME: usize = 33;
pub(crate) const DOGS_PATH_MAX: usize = 34;
pub(crate) const DOGS_IDLE_MOVE: usize = 35;
pub(crate) const DOGS_IDLE_MAX: usize = 36;
pub(crate) const DOGS_IDLE_RELOCATE: usize = 37;
pub(crate) const DOGS_FAILS: usize = 38;
pub(crate) const DOGS_RELOCATE_DIST_LO: usize = 39;
pub(crate) const DOGS_RELOCATE_DIST_HI: usize = 40;
pub(crate) const DOGS_DEAD_END_GAIN: usize = 41;
pub(crate) const DOGS_DEAD_ENDS: usize = 42;
pub(crate) const DOGS_EXPLORE_LO: usize = 43;
pub(crate) const DOGS_EXPLORE_HI: usize = 44;
pub(crate) const DOGS_EXPLORE_MIN: usize = 45;
pub(crate) const DOGS_JUMP_BITE: usize = 46;
pub(crate) const DOGS_ROPE_CHEW: usize = 47;
pub(crate) const DOGS_FLANK: usize = 48;
pub(crate) const DOGS_FLANK_MAX: usize = 49;
pub(crate) const DOGS_FLANK_FAR: usize = 50;
pub(crate) const DOGS_FLANK_NEAR: usize = 51;
pub(crate) const DOGS_WEAVE: usize = 52;
pub(crate) const DOGS_WEAVE_NEAR: usize = 53;
pub(crate) const DOGS_LEAP_RANGE_LO: usize = 54;
pub(crate) const DOGS_LEAP_RANGE_HI: usize = 55;
pub(crate) const DOGS_LEAP_SPEED: usize = 56;
pub(crate) const DOGS_LEAP_HEIGHT: usize = 57;
pub(crate) const DOGS_LEAP_DAMAGE: usize = 58;
pub(crate) const DOGS_LEAP_COOLDOWN: usize = 59;
pub(crate) const DOGS_GATHER_SPREAD: usize = 60;
pub(crate) const DOGS_GATHER_NEAR: usize = 61;
pub(crate) const DOGS_JOIN_RANGE: usize = 62;
pub(crate) const DOGS_STALK_LO: usize = 63;
pub(crate) const DOGS_STALK_HI: usize = 64;
pub(crate) const DOGS_DECIDE_EVERY: usize = 65;
pub(crate) const DOGS_HYSTERESIS: usize = 66;
pub(crate) const DOGS_SIEGE_RADIUS: usize = 67;
pub(crate) const DOGS_DECOY_DIST: usize = 68;
pub(crate) const DOGS_BEHIND: usize = 69;
pub(crate) const DOGS_RETREAT_DIST: usize = 70;
pub(crate) const DOGS_FAN: usize = 71;
pub(crate) const DOGS_STALKER_QUIET: usize = 72;
pub(crate) const DOGS_STALKER_SNEAK: usize = 73;
pub(crate) const DOGS_BARK_EVERY_LO: usize = 74;
pub(crate) const DOGS_BARK_EVERY_HI: usize = 75;
pub(crate) const DOGS_DOG_SIGHT: usize = 76;
pub(crate) const DOGS_DOG_MIN_SIGHT: usize = 77;
pub(crate) const DOGS_JUMP_CLEAR: usize = 78;
pub(crate) const DOGS_JUMP_UP: usize = 79;
pub(crate) const DOGS_JUMP_DROP: usize = 80;
pub(crate) const DOGS_JUMP_SPEED: usize = 81;
pub(crate) const DOGS_JUMP_ARC: usize = 82;
pub(crate) const DOGS_JUMP_COST: usize = 83;
pub(crate) const DOGS_CALL_RANGE: usize = 84;
pub(crate) const DOGS_LIVE: usize = 85;
pub(crate) const DOGS_MEMORY: usize = 86;
pub(crate) const DOGS_GUIDE_REPLAN: usize = 87;
pub(crate) const DOGS_GUIDE_MOVE: usize = 88;
pub(crate) const DOGS_BITE_RANGE: usize = 89;
pub(crate) const DOGS_BITE_DAMAGE: usize = 90;
pub(crate) const DOGS_BITE_EVERY: usize = 91;
pub(crate) const DOGS_STEP: usize = 92;
pub(crate) const DOGS_DROP: usize = 93;
pub(crate) const DOGS_EYE: usize = 94;
pub(crate) const DOGS_SIGHT_EVERY: usize = 95;
pub(crate) const DOGS_PAW_STRIDE_WALK: usize = 96;
pub(crate) const DOGS_PAW_STRIDE_RUN: usize = 97;
pub(crate) const DOGS_COHESION: usize = 98;
pub(crate) const DOGS_SPACING: usize = 99;
pub(crate) const DOGS_CRUMB: usize = 100;
pub(crate) const DOGS_CRUMBS: usize = 101;
pub(crate) const DOGS_PICKUP: usize = 102;
pub(crate) const DOGS_STUCK_CHECK: usize = 103;
pub(crate) const DOGS_PROGRESS: usize = 104;
pub(crate) const RIVALS_BASE_COUNT: usize = 105;
pub(crate) const RIVALS_SPAWN_EVERY: usize = 106;
pub(crate) const RIVALS_SPAWN_DIST_LO: usize = 107;
pub(crate) const RIVALS_SPAWN_DIST_HI: usize = 108;
pub(crate) const RIVALS_DESPAWN_DIST: usize = 109;
pub(crate) const RIVALS_HP: usize = 110;
pub(crate) const RIVALS_HEAL_AFTER: usize = 111;
pub(crate) const RIVALS_HEAL_RATE: usize = 112;
pub(crate) const RIVALS_TALL: usize = 113;
pub(crate) const RIVALS_LOW: usize = 114;
pub(crate) const RIVALS_EYE: usize = 115;
pub(crate) const RIVALS_RUN: usize = 116;
pub(crate) const RIVALS_SNEAK: usize = 117;
pub(crate) const RIVALS_ROPE_SPEED: usize = 118;
pub(crate) const RIVALS_JUMP_SPEED: usize = 119;
pub(crate) const RIVALS_THINK: usize = 120;
pub(crate) const RIVALS_SIGHT_FACTOR: usize = 121;
pub(crate) const RIVALS_MIN_SIGHT: usize = 122;
pub(crate) const RIVALS_SIGHT: usize = 123;
pub(crate) const RIVALS_NIGHT_SIGHT: usize = 124;
pub(crate) const RIVALS_HIDE_SHOOT: usize = 125;
pub(crate) const RIVALS_FLEE_HP: usize = 126;
pub(crate) const RIVALS_RELOAD: usize = 127;
pub(crate) const RIVALS_FIRE_GAP_LO: usize = 128;
pub(crate) const RIVALS_FIRE_GAP_HI: usize = 129;
pub(crate) const RIVALS_REACT_LO: usize = 130;
pub(crate) const RIVALS_REACT_HI: usize = 131;
pub(crate) const RIVALS_RANGE: usize = 132;
pub(crate) const RIVALS_DAMAGE: usize = 133;
pub(crate) const RIVALS_CREATURE_DAMAGE: usize = 134;
pub(crate) const RIVALS_GRACE: usize = 135;
pub(crate) const RIVALS_STUCK_TIME: usize = 136;
pub(crate) const RIVALS_STUCK_MOVE: usize = 137;
pub(crate) const RIVALS_ROPE_RANGE: usize = 138;
pub(crate) const RIVALS_ROPE_UP: usize = 139;
pub(crate) const RIVALS_SQUAD_RANGE: usize = 140;
pub(crate) const RIVALS_RING_LO: usize = 141;
pub(crate) const RIVALS_RING_HI: usize = 142;
pub(crate) const RIVALS_CLOSE_IN: usize = 143;
pub(crate) const RIVALS_MEMORY: usize = 144;
pub(crate) const RIVALS_BREACH_ROOF: usize = 145;
pub(crate) const RIVALS_COVER_NEAR: usize = 146;
pub(crate) const RIVALS_BODY_TIME: usize = 147;
pub(crate) const RIVALS_LOOT: usize = 148;
pub(crate) const RIVALS_TRACER: usize = 149;
pub(crate) const PLAYER_RADIUS: usize = 150;
pub(crate) const PLAYER_STAND: usize = 151;
pub(crate) const PLAYER_CROUCH: usize = 152;
pub(crate) const PLAYER_EYE_DROP: usize = 153;
pub(crate) const PLAYER_RUN: usize = 154;
pub(crate) const PLAYER_WALK: usize = 155;
pub(crate) const PLAYER_CRAWL: usize = 156;
pub(crate) const PLAYER_BRAKE: usize = 157;
pub(crate) const PLAYER_AIR_ACCEL: usize = 158;
pub(crate) const PLAYER_JUMP: usize = 159;
pub(crate) const PLAYER_CROUCH_JUMP: usize = 160;
pub(crate) const PLAYER_GRAVITY: usize = 161;
pub(crate) const PLAYER_JUMP_GRACE: usize = 162;
pub(crate) const PLAYER_MAX_FALL: usize = 163;
pub(crate) const PLAYER_STEP: usize = 164;
pub(crate) const PLAYER_SENSITIVITY: usize = 165;
pub(crate) const PLAYER_MAX_SUBSTEP: usize = 166;
pub(crate) const PLAYER_HANG: usize = 167;
pub(crate) const PLAYER_ROPE_SPEED: usize = 168;
pub(crate) const PLAYER_SAFE_FALL: usize = 169;
pub(crate) const PLAYER_FALL_DAMAGE: usize = 170;
pub(crate) const WEAPON_PISTOL_DAMAGE: usize = 171;
pub(crate) const WEAPON_FIRE_GAP: usize = 172;
pub(crate) const WEAPON_RELOAD_TIME: usize = 173;
pub(crate) const WEAPON_SPREAD_STILL: usize = 174;
pub(crate) const WEAPON_SPREAD_WALK: usize = 175;
pub(crate) const WEAPON_SPREAD_RUN: usize = 176;
pub(crate) const WEAPON_SPREAD_AIR: usize = 177;
pub(crate) const WEAPON_STREAK_COOL: usize = 178;
pub(crate) const WEAPON_RANGE: usize = 179;
pub(crate) const WEAPON_MARK_LIFE: usize = 180;
pub(crate) const WEAPON_MARK_FADE: usize = 181;
pub(crate) const WEAPON_MAX_MARKS: usize = 182;
pub(crate) const WEAPON_MARK_SIZE: usize = 183;
pub(crate) const WEAPON_SPARKS: usize = 184;
pub(crate) const WEAPON_SPARK_LIFE: usize = 185;
pub(crate) const WEAPON_FLASH: usize = 186;
pub(crate) const WEAPON_TICK_LEN: usize = 187;
pub(crate) const WEAPON_TICK_W: usize = 188;
pub(crate) const WEAPON_MIN_GAP: usize = 189;
pub(crate) const WATCHERS_MAX_ACTIVE: usize = 190;
pub(crate) const WATCHERS_SPAWN_EVERY_LO: usize = 191;
pub(crate) const WATCHERS_SPAWN_EVERY_HI: usize = 192;
pub(crate) const WATCHERS_SPAWN_DIST_LO: usize = 193;
pub(crate) const WATCHERS_SPAWN_DIST_HI: usize = 194;
pub(crate) const WATCHERS_FLEE: usize = 195;
pub(crate) const WATCHERS_CATCH: usize = 196;
pub(crate) const WATCHERS_REACT_LO: usize = 197;
pub(crate) const WATCHERS_REACT_HI: usize = 198;
pub(crate) const WATCHERS_LINGER_LO: usize = 199;
pub(crate) const WATCHERS_LINGER_HI: usize = 200;
pub(crate) const WATCHERS_CREEP_SPEED: usize = 201;
pub(crate) const WATCHERS_RUN_SPEED: usize = 202;
pub(crate) const WATCHERS_COVER_GRACE: usize = 203;
pub(crate) const WATCHERS_DUCK_TIME: usize = 204;
pub(crate) const WATCHERS_SEE_DIST: usize = 205;
pub(crate) const WATCHERS_STRANGER_HP: usize = 206;
pub(crate) const WATCHERS_AWARE_TIME: usize = 207;
pub(crate) const WATCHERS_HEAD: usize = 208;
pub(crate) const WATCHERS_FALL: usize = 209;
pub(crate) const WATCHERS_LIE: usize = 210;
pub(crate) const WATCHERS_SINK: usize = 211;
pub(crate) const LIGHTSTICKS_GRAVITY: usize = 212;
pub(crate) const LIGHTSTICKS_LIFE: usize = 213;
pub(crate) const LIGHTSTICKS_FADE: usize = 214;
pub(crate) const LIGHTSTICKS_MAX: usize = 215;
pub(crate) const LIGHTSTICKS_LUMENS: usize = 216;
pub(crate) const LIGHTSTICKS_RANGE: usize = 217;
pub(crate) const LIGHTSTICKS_LENGTH: usize = 218;
pub(crate) const OPTIC_START_ZOOM: usize = 219;
pub(crate) const OPTIC_MIN_ZOOM: usize = 220;
pub(crate) const OPTIC_MAX_ZOOM: usize = 221;
pub(crate) const OPTIC_ZOOM_STEP: usize = 222;
pub(crate) const OPTIC_PIXELS_PER_NOTCH: usize = 223;
pub(crate) const OPTIC_ZOOM_RATE: usize = 224;
pub(crate) const OPTIC_SIZE: usize = 225;
pub(crate) const OPTIC_LENS: usize = 226;
pub(crate) const DAYLIGHT_DAY_SECONDS: usize = 227;
pub(crate) const DAYLIGHT_SUN_LUX: usize = 228;
pub(crate) const DAYLIGHT_MOON_LUX: usize = 229;
pub(crate) const DAYLIGHT_DAY_AMBIENT: usize = 230;
pub(crate) const DAYLIGHT_NIGHT_AMBIENT: usize = 231;
pub(crate) const DAYLIGHT_DISC_DISTANCE: usize = 232;
pub(crate) const DAYLIGHT_SUN_RADIUS: usize = 233;
pub(crate) const DAYLIGHT_MOON_RADIUS: usize = 234;
pub(crate) const CARS_CHANCE: usize = 235;
pub(crate) const CARS_LANE: usize = 236;
pub(crate) const CARS_LENGTH: usize = 237;
pub(crate) const CARS_WIDTH: usize = 238;
pub(crate) const CARS_HEIGHT: usize = 239;
pub(crate) const CARS_ACCEL: usize = 240;
pub(crate) const CARS_BRAKE: usize = 241;
pub(crate) const CARS_LOOK_AHEAD: usize = 242;
pub(crate) const SOUND_SPATIAL_SCALE: usize = 243;
pub(crate) const SOUND_STRIDE_WALK: usize = 244;
pub(crate) const SOUND_STRIDE_RUN: usize = 245;
pub(crate) const SOUND_HEAR_CROUCH: usize = 246;
pub(crate) const SOUND_HEAR_WALK: usize = 247;
pub(crate) const SOUND_HEAR_RUN: usize = 248;
pub(crate) const SOUND_HEAR_LAND: usize = 249;
pub(crate) const SOUND_HEAR_SHOT: usize = 250;
pub(crate) const FLASHLIGHT_DAY_RANGE: usize = 251;
pub(crate) const FLASHLIGHT_NIGHT_RANGE: usize = 252;
pub(crate) const FLASHLIGHT_LIGHT_RANGE: usize = 253;
pub(crate) const FLASHLIGHT_ROPE_RANGE: usize = 254;
pub(crate) const FLASHLIGHT_LUMENS: usize = 255;
pub(crate) const HEALTH_REGEN: usize = 256;
pub(crate) const HEALTH_REGEN_AFTER: usize = 257;
pub(crate) const HEALTH_DEAD_TIME: usize = 258;
pub(crate) const HEALTH_BAR_W: usize = 259;
pub(crate) const DIRECTOR_WINDOW: usize = 260;
pub(crate) const DIRECTOR_EVERY: usize = 261;
pub(crate) const DIRECTOR_WARMUP: usize = 262;
pub(crate) const DIRECTOR_AI_WAIT: usize = 263;
pub(crate) const ARTIFACTS_PICK: usize = 264;
pub(crate) const ARTIFACTS_LIGHT_RANGE: usize = 265;
pub(crate) const ARTIFACTS_LUMENS: usize = 266;
pub(crate) const ROPES_RANGE: usize = 267;
pub(crate) const ROPES_MIN_LENGTH: usize = 268;
pub(crate) const CLOUDS_RANGE: usize = 269;
pub(crate) const DOGS_MINI_SIZE: usize = 270;
pub(crate) const DOGS_HUGE_SIZE: usize = 271;
pub(crate) const DOGS_SIZE_SPEED: usize = 272;
pub(crate) const DOGS_SOLO_SIZE: usize = 273;
pub(crate) const DOGS_HUGE_HEALTH: usize = 274;
pub(crate) const DOGS_MINI_HEALTH: usize = 275;
pub(crate) const DOGS_MINI_SWARM: usize = 276;
pub(crate) const DOGS_MINI_KILL: usize = 277;

static VALUES: [AtomicU32; COUNT] = [
    AtomicU32::new(f32::to_bits(30.0)),
    AtomicU32::new(f32::to_bits(1.0)),
    AtomicU32::new(f32::to_bits(15.0)),
    AtomicU32::new(f32::to_bits(20.0)),
    AtomicU32::new(f32::to_bits(8.0)),
    AtomicU32::new(f32::to_bits(12.0)),
    AtomicU32::new(f32::to_bits(3.0)),
    AtomicU32::new(f32::to_bits(11.0)),
    AtomicU32::new(f32::to_bits(0.35)),
    AtomicU32::new(f32::to_bits(1.25)),
    AtomicU32::new(f32::to_bits(1.5)),
    AtomicU32::new(f32::to_bits(70.0)),
    AtomicU32::new(f32::to_bits(2.0)),
    AtomicU32::new(f32::to_bits(3.0)),
    AtomicU32::new(f32::to_bits(4.0)),
    AtomicU32::new(f32::to_bits(6.0)),
    AtomicU32::new(f32::to_bits(40.0)),
    AtomicU32::new(f32::to_bits(110.0)),
    AtomicU32::new(f32::to_bits(4.0)),
    AtomicU32::new(f32::to_bits(45.0)),
    AtomicU32::new(f32::to_bits(80.0)),
    AtomicU32::new(f32::to_bits(120.0)),
    AtomicU32::new(f32::to_bits(2.2)),
    AtomicU32::new(f32::to_bits(9.5)),
    AtomicU32::new(f32::to_bits(0.5)),
    AtomicU32::new(f32::to_bits(1.8)),
    AtomicU32::new(f32::to_bits(15.0)),
    AtomicU32::new(f32::to_bits(60.0)),
    AtomicU32::new(f32::to_bits(0.7)),
    AtomicU32::new(f32::to_bits(32.0)),
    AtomicU32::new(f32::to_bits(70.0)),
    AtomicU32::new(f32::to_bits(8000.0)),
    AtomicU32::new(f32::to_bits(1.5)),
    AtomicU32::new(f32::to_bits(1.0)),
    AtomicU32::new(f32::to_bits(10.0)),
    AtomicU32::new(f32::to_bits(0.5)),
    AtomicU32::new(f32::to_bits(1.0)),
    AtomicU32::new(f32::to_bits(4.0)),
    AtomicU32::new(f32::to_bits(2.0)),
    AtomicU32::new(f32::to_bits(30.0)),
    AtomicU32::new(f32::to_bits(70.0)),
    AtomicU32::new(f32::to_bits(3.0)),
    AtomicU32::new(f32::to_bits(4.0)),
    AtomicU32::new(f32::to_bits(15.0)),
    AtomicU32::new(f32::to_bits(30.0)),
    AtomicU32::new(f32::to_bits(6.0)),
    AtomicU32::new(f32::to_bits(2.4)),
    AtomicU32::new(f32::to_bits(1.5)),
    AtomicU32::new(f32::to_bits(45.0)),
    AtomicU32::new(f32::to_bits(80.0)),
    AtomicU32::new(f32::to_bits(14.0)),
    AtomicU32::new(f32::to_bits(3.0)),
    AtomicU32::new(f32::to_bits(0.8)),
    AtomicU32::new(f32::to_bits(4.0)),
    AtomicU32::new(f32::to_bits(2.0)),
    AtomicU32::new(f32::to_bits(5.0)),
    AtomicU32::new(f32::to_bits(15.0)),
    AtomicU32::new(f32::to_bits(1.0)),
    AtomicU32::new(f32::to_bits(1.5)),
    AtomicU32::new(f32::to_bits(2.5)),
    AtomicU32::new(f32::to_bits(8.0)),
    AtomicU32::new(f32::to_bits(10.0)),
    AtomicU32::new(f32::to_bits(100.0)),
    AtomicU32::new(f32::to_bits(8.0)),
    AtomicU32::new(f32::to_bits(12.0)),
    AtomicU32::new(f32::to_bits(1.0)),
    AtomicU32::new(f32::to_bits(0.1)),
    AtomicU32::new(f32::to_bits(12.0)),
    AtomicU32::new(f32::to_bits(8.0)),
    AtomicU32::new(f32::to_bits(4.0)),
    AtomicU32::new(f32::to_bits(25.0)),
    AtomicU32::new(f32::to_bits(6.0)),
    AtomicU32::new(f32::to_bits(12.0)),
    AtomicU32::new(f32::to_bits(0.8)),
    AtomicU32::new(f32::to_bits(2.0)),
    AtomicU32::new(f32::to_bits(6.0)),
    AtomicU32::new(f32::to_bits(1.6)),
    AtomicU32::new(f32::to_bits(40.0)),
    AtomicU32::new(f32::to_bits(1.5)),
    AtomicU32::new(f32::to_bits(1.2)),
    AtomicU32::new(f32::to_bits(4.5)),
    AtomicU32::new(f32::to_bits(6.0)),
    AtomicU32::new(f32::to_bits(1.9)),
    AtomicU32::new(f32::to_bits(3.0)),
    AtomicU32::new(f32::to_bits(90.0)),
    AtomicU32::new(f32::to_bits(0.5)),
    AtomicU32::new(f32::to_bits(30.0)),
    AtomicU32::new(f32::to_bits(2.0)),
    AtomicU32::new(f32::to_bits(3.0)),
    AtomicU32::new(f32::to_bits(1.3)),
    AtomicU32::new(f32::to_bits(12.0)),
    AtomicU32::new(f32::to_bits(0.9)),
    AtomicU32::new(f32::to_bits(0.6)),
    AtomicU32::new(f32::to_bits(3.0)),
    AtomicU32::new(f32::to_bits(0.6)),
    AtomicU32::new(f32::to_bits(0.2)),
    AtomicU32::new(f32::to_bits(0.45)),
    AtomicU32::new(f32::to_bits(0.8)),
    AtomicU32::new(f32::to_bits(6.0)),
    AtomicU32::new(f32::to_bits(1.2)),
    AtomicU32::new(f32::to_bits(1.5)),
    AtomicU32::new(f32::to_bits(600.0)),
    AtomicU32::new(f32::to_bits(30.0)),
    AtomicU32::new(f32::to_bits(1.5)),
    AtomicU32::new(f32::to_bits(0.7)),
    AtomicU32::new(f32::to_bits(4.0)),
    AtomicU32::new(f32::to_bits(2.5)),
    AtomicU32::new(f32::to_bits(50.0)),
    AtomicU32::new(f32::to_bits(95.0)),
    AtomicU32::new(f32::to_bits(170.0)),
    AtomicU32::new(f32::to_bits(100.0)),
    AtomicU32::new(f32::to_bits(6.0)),
    AtomicU32::new(f32::to_bits(2.0)),
    AtomicU32::new(f32::to_bits(1.8)),
    AtomicU32::new(f32::to_bits(1.15)),
    AtomicU32::new(f32::to_bits(1.6)),
    AtomicU32::new(f32::to_bits(6.0)),
    AtomicU32::new(f32::to_bits(2.4)),
    AtomicU32::new(f32::to_bits(5.0)),
    AtomicU32::new(f32::to_bits(6.0)),
    AtomicU32::new(f32::to_bits(0.4)),
    AtomicU32::new(f32::to_bits(1.8)),
    AtomicU32::new(f32::to_bits(35.0)),
    AtomicU32::new(f32::to_bits(60.0)),
    AtomicU32::new(f32::to_bits(30.0)),
    AtomicU32::new(f32::to_bits(20.0)),
    AtomicU32::new(f32::to_bits(0.35)),
    AtomicU32::new(f32::to_bits(2.0)),
    AtomicU32::new(f32::to_bits(0.55)),
    AtomicU32::new(f32::to_bits(0.95)),
    AtomicU32::new(f32::to_bits(0.35)),
    AtomicU32::new(f32::to_bits(0.9)),
    AtomicU32::new(f32::to_bits(70.0)),
    AtomicU32::new(f32::to_bits(9.0)),
    AtomicU32::new(f32::to_bits(25.0)),
    AtomicU32::new(f32::to_bits(15.0)),
    AtomicU32::new(f32::to_bits(2.0)),
    AtomicU32::new(f32::to_bits(0.5)),
    AtomicU32::new(f32::to_bits(60.0)),
    AtomicU32::new(f32::to_bits(2.5)),
    AtomicU32::new(f32::to_bits(150.0)),
    AtomicU32::new(f32::to_bits(18.0)),
    AtomicU32::new(f32::to_bits(9.0)),
    AtomicU32::new(f32::to_bits(0.6)),
    AtomicU32::new(f32::to_bits(25.0)),
    AtomicU32::new(f32::to_bits(8.0)),
    AtomicU32::new(f32::to_bits(8.0)),
    AtomicU32::new(f32::to_bits(25.0)),
    AtomicU32::new(f32::to_bits(2.0)),
    AtomicU32::new(f32::to_bits(0.07)),
    AtomicU32::new(f32::to_bits(0.35)),
    AtomicU32::new(f32::to_bits(1.8)),
    AtomicU32::new(f32::to_bits(0.9)),
    AtomicU32::new(f32::to_bits(0.15)),
    AtomicU32::new(f32::to_bits(12.0)),
    AtomicU32::new(f32::to_bits(3.0)),
    AtomicU32::new(f32::to_bits(2.0)),
    AtomicU32::new(f32::to_bits(48.0)),
    AtomicU32::new(f32::to_bits(4.0)),
    AtomicU32::new(f32::to_bits(7.5)),
    AtomicU32::new(f32::to_bits(8.2)),
    AtomicU32::new(f32::to_bits(30.0)),
    AtomicU32::new(f32::to_bits(0.12)),
    AtomicU32::new(f32::to_bits(50.0)),
    AtomicU32::new(f32::to_bits(0.55)),
    AtomicU32::new(f32::to_bits(0.0006)),
    AtomicU32::new(f32::to_bits(0.15)),
    AtomicU32::new(f32::to_bits(1.9)),
    AtomicU32::new(f32::to_bits(5.0)),
    AtomicU32::new(f32::to_bits(13.0)),
    AtomicU32::new(f32::to_bits(7.0)),
    AtomicU32::new(f32::to_bits(25.0)),
    AtomicU32::new(f32::to_bits(0.12)),
    AtomicU32::new(f32::to_bits(1.3)),
    AtomicU32::new(f32::to_bits(0.3)),
    AtomicU32::new(f32::to_bits(1.2)),
    AtomicU32::new(f32::to_bits(3.5)),
    AtomicU32::new(f32::to_bits(5.0)),
    AtomicU32::new(f32::to_bits(0.35)),
    AtomicU32::new(f32::to_bits(150.0)),
    AtomicU32::new(f32::to_bits(60.0)),
    AtomicU32::new(f32::to_bits(3.0)),
    AtomicU32::new(f32::to_bits(300.0)),
    AtomicU32::new(f32::to_bits(0.07)),
    AtomicU32::new(f32::to_bits(9.0)),
    AtomicU32::new(f32::to_bits(0.35)),
    AtomicU32::new(f32::to_bits(0.05)),
    AtomicU32::new(f32::to_bits(9.0)),
    AtomicU32::new(f32::to_bits(2.0)),
    AtomicU32::new(f32::to_bits(3.0)),
    AtomicU32::new(f32::to_bits(5.0)),
    AtomicU32::new(f32::to_bits(1.5)),
    AtomicU32::new(f32::to_bits(4.0)),
    AtomicU32::new(f32::to_bits(18.0)),
    AtomicU32::new(f32::to_bits(80.0)),
    AtomicU32::new(f32::to_bits(16.0)),
    AtomicU32::new(f32::to_bits(3.0)),
    AtomicU32::new(f32::to_bits(0.4)),
    AtomicU32::new(f32::to_bits(1.2)),
    AtomicU32::new(f32::to_bits(5.0)),
    AtomicU32::new(f32::to_bits(14.0)),
    AtomicU32::new(f32::to_bits(1.6)),
    AtomicU32::new(f32::to_bits(8.0)),
    AtomicU32::new(f32::to_bits(0.4)),
    AtomicU32::new(f32::to_bits(0.35)),
    AtomicU32::new(f32::to_bits(120.0)),
    AtomicU32::new(f32::to_bits(60.0)),
    AtomicU32::new(f32::to_bits(4.0)),
    AtomicU32::new(f32::to_bits(2.3)),
    AtomicU32::new(f32::to_bits(0.6)),
    AtomicU32::new(f32::to_bits(2.0)),
    AtomicU32::new(f32::to_bits(4.0)),
    AtomicU32::new(f32::to_bits(18.0)),
    AtomicU32::new(f32::to_bits(300.0)),
    AtomicU32::new(f32::to_bits(10.0)),
    AtomicU32::new(f32::to_bits(10.0)),
    AtomicU32::new(f32::to_bits(1200000.0)),
    AtomicU32::new(f32::to_bits(57.0)),
    AtomicU32::new(f32::to_bits(0.16)),
    AtomicU32::new(f32::to_bits(10.0)),
    AtomicU32::new(f32::to_bits(2.0)),
    AtomicU32::new(f32::to_bits(30.0)),
    AtomicU32::new(f32::to_bits(1.15)),
    AtomicU32::new(f32::to_bits(40.0)),
    AtomicU32::new(f32::to_bits(12.0)),
    AtomicU32::new(f32::to_bits(1024.0)),
    AtomicU32::new(f32::to_bits(0.48)),
    AtomicU32::new(f32::to_bits(1200.0)),
    AtomicU32::new(f32::to_bits(8000.0)),
    AtomicU32::new(f32::to_bits(350.0)),
    AtomicU32::new(f32::to_bits(300.0)),
    AtomicU32::new(f32::to_bits(25.0)),
    AtomicU32::new(f32::to_bits(400.0)),
    AtomicU32::new(f32::to_bits(9.0)),
    AtomicU32::new(f32::to_bits(7.0)),
    AtomicU32::new(f32::to_bits(0.3)),
    AtomicU32::new(f32::to_bits(1.2)),
    AtomicU32::new(f32::to_bits(4.2)),
    AtomicU32::new(f32::to_bits(1.8)),
    AtomicU32::new(f32::to_bits(1.6)),
    AtomicU32::new(f32::to_bits(5.0)),
    AtomicU32::new(f32::to_bits(18.0)),
    AtomicU32::new(f32::to_bits(10.0)),
    AtomicU32::new(f32::to_bits(0.12)),
    AtomicU32::new(f32::to_bits(0.8)),
    AtomicU32::new(f32::to_bits(1.9)),
    AtomicU32::new(f32::to_bits(1.5)),
    AtomicU32::new(f32::to_bits(4.0)),
    AtomicU32::new(f32::to_bits(22.0)),
    AtomicU32::new(f32::to_bits(14.0)),
    AtomicU32::new(f32::to_bits(90.0)),
    AtomicU32::new(f32::to_bits(25.0)),
    AtomicU32::new(f32::to_bits(12.0)),
    AtomicU32::new(f32::to_bits(70.0)),
    AtomicU32::new(f32::to_bits(60.0)),
    AtomicU32::new(f32::to_bits(4000000.0)),
    AtomicU32::new(f32::to_bits(0.5)),
    AtomicU32::new(f32::to_bits(8.0)),
    AtomicU32::new(f32::to_bits(3.0)),
    AtomicU32::new(f32::to_bits(180.0)),
    AtomicU32::new(f32::to_bits(180.0)),
    AtomicU32::new(f32::to_bits(45.0)),
    AtomicU32::new(f32::to_bits(60.0)),
    AtomicU32::new(f32::to_bits(60.0)),
    AtomicU32::new(f32::to_bits(1.4)),
    AtomicU32::new(f32::to_bits(45.0)),
    AtomicU32::new(f32::to_bits(60000.0)),
    AtomicU32::new(f32::to_bits(60.0)),
    AtomicU32::new(f32::to_bits(3.0)),
    AtomicU32::new(f32::to_bits(320.0)),
    AtomicU32::new(f32::to_bits(0.3)),
    AtomicU32::new(f32::to_bits(3.0)),
    AtomicU32::new(f32::to_bits(0.5)),
    AtomicU32::new(f32::to_bits(4.0)),
    AtomicU32::new(f32::to_bits(10.0)),
    AtomicU32::new(f32::to_bits(0.004)),
    AtomicU32::new(f32::to_bits(30.0)),
    AtomicU32::new(f32::to_bits(60.0)),
];

/// The value of parameter `i`.
#[inline]
pub(crate) fn get(i: usize) -> f32 {
    f32::from_bits(VALUES[i].load(Ordering::Relaxed))
}

/// Sets parameter `i`, kept in its range (whole when it counts something); the value set. A value that is
/// not a number changes nothing.
pub(crate) fn set(i: usize, v: f32) -> f32 {
    if v.is_nan() {
        return get(i);
    }
    let d = &DEFS[i];
    let mut v = v.clamp(d.lo, d.hi);
    if d.whole {
        v = v.round();
    }
    VALUES[i].store(v.to_bits(), Ordering::Relaxed);
    v
}

/// Every parameter back to its designed value.
pub(crate) fn reset() {
    for (i, d) in DEFS.iter().enumerate() {
        VALUES[i].store(d.default.to_bits(), Ordering::Relaxed);
    }
}

/// The parameters changed from the design, as "id value" (empty when none).
pub(crate) fn changes() -> String {
    DEFS.iter()
        .enumerate()
        .filter(|(i, d)| get(*i) != d.default)
        .map(|(i, d)| format!("{} {}", d.id, short(get(i))))
        .collect::<Vec<_>>()
        .join(", ")
}

pub(crate) fn short(v: f32) -> String {
    format!("{v:.2}")
        .trim_end_matches('0')
        .trim_end_matches('.')
        .to_string()
}

/// Spoken words for id parts.
const SYNONYMS: [(&str, &str); 16] = [
    ("dog", "dogs"),
    ("creature", "dogs"),
    ("creatures", "dogs"),
    ("pack", "dogs"),
    ("packs", "dogs"),
    ("stranger", "watchers"),
    ("strangers", "watchers"),
    ("rival", "rivals"),
    ("players", "rivals"),
    ("soldiers", "rivals"),
    ("gun", "weapon"),
    ("pistol", "weapon"),
    ("car", "cars"),
    ("stick", "lightsticks"),
    ("sticks", "lightsticks"),
    ("rope", "ropes"),
];

fn word_set(text: &str) -> Vec<String> {
    let mut w: Vec<String> = text
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|s| s.len() > 1)
        .map(str::to_string)
        .collect();
    let extra: Vec<String> = w
        .iter()
        .filter_map(|x| SYNONYMS.iter().find(|s| s.0 == x).map(|s| s.1.to_string()))
        .collect();
    w.extend(extra);
    w
}

/// How well a line names parameter `i`: id parts it contains (the module counts half), plus a little for
/// words of the meaning.
fn score(words: &[String], i: usize) -> f32 {
    let d = &DEFS[i];
    let mut parts = d.id.split('_');
    let module = parts.next().unwrap_or_default();
    let mut s = 0.0;
    if words.iter().any(|w| w == module) {
        s += 0.5;
    }
    for p in parts {
        if p.len() > 1 && words.iter().any(|w| w == p || w.trim_end_matches('s') == p) {
            s += 1.0;
        }
    }
    let meaning = word_set(d.meaning);
    s + 0.1
        * words
            .iter()
            .filter(|w| w.len() > 3 && meaning.contains(w))
            .count() as f32
}

/// The parameter a line names clearly: its exact id, else the best score of at least 1.5 that no other
/// parameter ties.
pub(crate) fn find(line: &str) -> Option<(usize, f32)> {
    let lower = line.to_lowercase().replace(' ', "_");
    if let Some(i) = DEFS.iter().position(|d| lower.contains(d.id)) {
        return Some((i, 10.0));
    }
    let words = word_set(line);
    let mut ranked: Vec<(usize, f32)> = (0..COUNT).map(|i| (i, score(&words, i))).collect();
    ranked.sort_by(|a, b| b.1.total_cmp(&a.1));
    match ranked.as_slice() {
        [(i, s), (_, t), ..] if *s >= 1.5 && s - t >= 0.3 => Some((*i, *s)),
        _ => None,
    }
}

/// The parameters a line may be about (best `n` by score, at least one id part), for the AI agent.
pub(crate) fn relevant(line: &str, n: usize) -> Vec<usize> {
    let words = word_set(line);
    let mut ranked: Vec<(usize, f32)> = (0..COUNT)
        .map(|i| (i, score(&words, i)))
        .filter(|(_, s)| *s >= 1.0)
        .collect();
    ranked.sort_by(|a, b| b.1.total_cmp(&a.1));
    ranked.into_iter().take(n).map(|(i, _)| i).collect()
}

/// Parameter `i` by its id.
pub(crate) fn by_id(id: &str) -> Option<usize> {
    DEFS.iter().position(|d| d.id == id)
}

/// The values the program starts with, noted before any test changed one.
#[cfg(test)]
static START: std::sync::OnceLock<Vec<f32>> = std::sync::OnceLock::new();

/// Held by a test while it changes parameters or needs them all as designed: the values are shared by all
/// tests of a run (the first taker notes the values of the start). Such tests change only parameters no
/// other test reads.
#[cfg(test)]
pub(crate) fn test_lock() -> std::sync::MutexGuard<'static, ()> {
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    START.get_or_init(|| (0..COUNT).map(get).collect());
    guard
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Defaults are in range, ids unique, set clamps and reset restores.
    #[test]
    fn params_keep_ranges() {
        let _lock = test_lock();
        let start = START.get().unwrap();
        let mut ids: Vec<&str> = DEFS.iter().map(|d| d.id).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), COUNT);
        for (i, d) in DEFS.iter().enumerate() {
            assert!(d.lo <= d.default && d.default <= d.hi, "{}", d.id);
            assert_eq!(start[i], d.default);
        }
        let i = 0;
        assert_eq!(set(i, 1e9), DEFS[i].hi);
        // Not a number: nothing changes.
        assert_eq!(set(i, f32::NAN), DEFS[i].hi);
        assert_eq!(get(i), DEFS[i].hi);
        reset();
        assert_eq!(get(i), DEFS[i].default);
    }
}
