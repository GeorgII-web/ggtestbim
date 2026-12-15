//! The watch's game knowledge ("skills"): short cards on how the game really works (dogs, strangers, night,
//! artifacts, weapons, tools, the director, saving games, the city and its form, the city's look, weather and the rest of the world), with the numbers the code uses. A question gets the cards whose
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

pub(crate) const CARDS: [Card; 24] = [
    Card {
        topic: "other players",
        keywords: &[
            "player", "players", "rival", "rivals", "enemy", "enemies", "friend", "friends",
            "squad", "team", "surround", "shoot", "shooting", "gunmen", "people", "others",
        ],
        text: "Other players carry pistols and ropes. Their armband and gloves show their side: red enemies (red \
jackets, violet on the radar), green friends (blue jackets, cyan on the radar; your bullets pass them), \
yellow neutral (grey jackets; shoot one and those near it turn on you). Creatures show their side in their \
eyes the same way: green friends and pets, yellow neutral, red enemies. Friends and enemies shoot their foes, collect artifacts, supplies and better weapons (one that falls \
drops all it carried: artifacts, the weapon it took, an ammo box, a jetpack) and fire artifacts \
as blasts (one every 8 s, a hit kills) at big creatures or three foes together; an enemy also blasts the \
wall you hide behind; a friend never fires one near you. Many hide in buildings at night. They weigh the \
odds: a side that is weaker (three pistols against a well armed player) or has nothing to gain hides in \
buildings and behind walls and holds fire unless you come close; hit in the open they run into cover or \
back, then fire again from cover or on the move. A plain enemy minds its own business and shoots what is \
worth more (what hit it, one carrying artifacts, what is close); once you hurt it or its band it is angry \
for a minute and traces you to kill. Angry enemies that see you tell their squad; a squad spreads round \
you from cover and closes the ring, and when you are indoors one comes in while the rest hold outside. \
Neutral and enemy players near each other team up in bands of up to eight that walk in a column behind a \
leader; when one of a band fights, the others go round its target from both sides; creature packs of \
their side join a band and keep near its leader. A band shares what it knows of you, and neutrals stand by \
each other. Friendly creature packs near you join your team and hunt the enemies around you. Running, \
jumping and crouching make you harder to hit; they reload after 15 shots.",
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
hits kill one. Neutral strangers call nobody until you shoot one; friendly ones have green eyes, stay out and \
whistle the hunting creatures away from you.",
    },
    Card {
        topic: "sides",
        keywords: &[
            "side", "sides", "neutral", "ally", "allies", "allied", "hostile", "provoke",
            "provoked", "fight", "fights", "friendly", "peaceful", "tame", "friends", "enemies",
            "rally", "peace", "war",
        ],
        text: "Every creature kind, the strangers and the other players have a side: enemy, neutral or friend, \
or a mix. Enemies hunt you; friends hunt the enemies within sight, come when you are in trouble and never \
bite you (your bullets pass them unless friendly fire is on); neutrals wander and only fight back. Shoot a \
neutral and its pack or the neutral players near it turn hostile for good, unless provoking is off: then \
they run. Creatures fight for real: the bigger one bites harder. Eyes and radar: red enemies, amber \
neutrals, green friends. Strangers: neutral ones call nobody, friendly ones whistle hunters away; other \
players: friends fight your enemies, neutrals shoot back only at who shot them. Ask by voice: \"make the \
spiders friendly\", \"make the dogs neutral\", \"the bears are my enemies\", \"half of the spiders are \
friendly\", \"make the strangers friendly\", \"make the players neutral\", \"everyone is my friend\", \
\"world peace\", \"war\", \"spawn five friendly bears\" or \"spawn four bears on my side\" (that pack \
only; \"make the bears hostile\" turns it too), \"give me a friendly dragon\", \"add friendly cats\" (a new \
kind on that side), \"make the bears friendly and everyone else neutral\", \"friendly fire on\", \
\"neutrals never fight back\"; \"kill the enemies\" kills only the hostile ones. \"Friends, to me\", \
\"protect me\" or \"everybody help me\" calls every \
friend within 150 m to stay near you for 30 s. The watch tells you when your pet is \
attacked, when a neutral near you is (kill its attacker and it joins you) and, when enemies outnumber you, \
where your nearest friends are. \"Who is on my side?\" names every group's side; \"undo\" \
or \"cancel that\" takes a wrong change back.",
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
            "reload", "supplies", "jetpack", "god", "medkit", "pack",
        ],
        text: "The weapon in hand shows at the bottom right with its key and rounds; R reloads. The pistol \
(key 1) does 25 damage a hit: a stranger takes 3 hits, a dog 1 to 7 (night dogs and big ones are tougher); \
the artifact gun (key 2) uses one carried artifact a shot and kills at once. Shotguns, rifles, miniguns, \
rockets, grenades, beams and blades each hit their own way; a rocket or grenade blasts what is near where it \
ends and can hurt you too. Each shot is heard as far as its weapon is loud (a pistol 90 m, a silent one not \
at all). Health regrows slowly after 8 s without damage, a healing gun heals friends. A fall of more than \
about one storey hurts. Supplies lie in buildings, pits and streets (more with the supplies setting): a \
health pack gives back half your health, an ammo box fills every weapon, a jetpack lets you fly for 25 s \
(Space up, Ctrl down), god mode keeps all damage off for 15 s; the time left shows at the bottom. Other \
players go for them too and fight over them.",
    },
    Card {
        topic: "the arsenal",
        keywords: &[
            "weapons",
            "gun",
            "guns",
            "arsenal",
            "shotgun",
            "minigun",
            "rifle",
            "sniper",
            "rocket",
            "rockets",
            "grenade",
            "grenades",
            "laser",
            "beam",
            "sword",
            "club",
            "ray",
            "melee",
            "revolver",
            "cannon",
            "plasma",
            "flamethrower",
            "railgun",
            "crossbow",
            "axe",
            "hammer",
            "loot",
            "found",
            "rare",
            "legendary",
        ],
        text: "You carry the pistol on key 1 and the artifact gun on key 2 (one artifact a shot, it kills at \
once); keys 1 to 9 draw the weapon on that key, pressed again the next one on it. Up to 12 weapons: shotgun \
(pellets), rifle, sniper (with a scope), minigun and smg (hold the button), revolver, rocket launcher and \
cannon (blast on contact), grenade launcher (grenades bounce and go off after 2.5 s), laser (a beam while \
held), plasma gun, sword, club, battle axe and war hammer (close range), flamethrower (short range), railgun \
(goes through several bodies), crossbow (a bolt that drops), lightning gun (a short beam through bodies), \
burst rifle, nailgun, hand grenades, friend ray (makes a creature's pack, a stranger or a player \
your friend), rage ray, shrink and growth rays, push gun and healing gun (heals your friends). Say \"give me \
a rocket launcher\", \"give me every weapon\", \"next weapon\", \"take my weapons away\", \"normal \
weapons\". Any weapon changes by voice: \"make the pistol automatic\", \"pistol with 50 rounds\", \"faster \
fire rate\", \"no recoil\", \"instant reload\", \"put a scope on the pistol\", \"make the pistol \
silent\", \"make my gun shoot rockets\", \"make my gun kill with one shot\", \"make the pistol red\", \"a \
gun that makes creatures friendly\", \"shrink ray\", \"create a gun called shredder: a minigun with \
explosive bullets and three barrels\", \"rename the pistol to old faithful\", \"reset the pistol\"; \
\"switch to\" a weapon draws it, \"remove\" drops it. Other players carry the pistol unless given another: \
\"give the other players shotguns\". Keys: 1 the pistol, 2 the artifact gun, 3 the bombs, 4 the light \
sticks, 5 to 0 the other weapons; Q takes the next one, and pressing a key again takes the next weapon on it. \
Infinite ammo keeps every magazine full. Random weapons lie in the streets, each under a beam of light (white common, blue \
rare, violet epic, gold legendary) and on the radar: walk into one to take it in hand. Each is one of a \
kind, stronger the rarer it is, with traits such as explosive, homing, automatic or endless ammo. With 12 \
weapons the one in your hand is left there instead. \"More weapons on the map\" or \"no weapons on the \
map\" changes how many lie around.",
    },
    Card {
        topic: "blasts",
        keywords: &[
            "blast",
            "blasts",
            "bomb",
            "bombs",
            "explode",
            "explosion",
            "debris",
            "wreck",
            "wrecks",
            "smash",
            "crater",
            "dynamite",
            "grenade",
        ],
        text: "Key 3 takes bombs in hand; a click throws one that blasts 1.5 s later and cuts a 3 m hole in \
whatever it lies on. The \
artifact gun's shot (key 2, one artifact each) blasts a 2.5 m hole where it hits, so you can open a wall or \
a floor anywhere. A blast hurts and throws back everything near it, less with the distance and not behind \
solid cover; your own blasts hurt you too unless self damage is off, and spare friends and pets unless \
friendly fire is on. Creatures caught in it die or are thrown back. Debris flies, lies 20 s and hurts when it hits you fast. Creatures of size 5 and \
more smash through buildings as they walk. Settings: destructible, blast size and damage, debris amount and \
life, self damage, the smallest size that smashes, bullets that blast (0-3 m) and the \
artifact gun's blast. Falling floors crush what is under them. Blasts dig into the ground too: blast after \
blast a crater goes down to 200 m.",
    },
    Card {
        topic: "destruction",
        keywords: &[
            "destroy",
            "destruction",
            "destructible",
            "indestructible",
            "collapse",
            "collapses",
            "earthquake",
            "meteor",
            "meteors",
            "flatten",
            "rebuild",
            "repair",
            "demolish",
            "blow",
            "rubble",
            "ruins",
        ],
        text: "Walls, floors, stairs and roofs can all be destroyed, and what loses its support falls and \
breaks into rubble; a building left standing on a small piece of its walls, or with a crater under one \
side, tips over and falls on its side. Blasts throw you, creatures and other players through the air, \
flying debris knocks them, and whoever stands where the ground is blown away falls into the hole. Say \"blow that up\" or \"a huge explosion over there\" for a blast where you look \
(small 1.5 m, normal 3, big 6, huge 12, nuclear 30, or \"a ten meter explosion\"); \"destroy that \
building\" brings the building you look at down, \"start an earthquake\" shakes the ground and breaks \
buildings within 100 m (weak, normal or strong); a building that stands on less than 60 % of its walls \
comes down in any earthquake, the others crack. Earthquakes also come by themselves every few minutes \
(\"no earthquakes\" stops that); the ground trembles and the watch warns about 20 s before one. \"meteor shower\" drops 12 meteors around you, \"drop a \
meteor on that building\" one there, \"blow up the dogs\" bombs the nearest group of them in view, \"level \
the city\" destroys every building near you, \"rebuild the city\" repairs everything. Settings: \"make \
buildings indestructible\", \"nothing collapses\" (buildings are blasted storey by storey instead), \"weak \
buildings\", \"bigger explosions\", \"more debris\", \"debris stays longer\", \"explosive bullets\", \
\"explosions do not hurt me\", \"big creatures smash buildings\"; low gravity slows debris and falls. Damage \
is never saved and undo does not bring it back; a rebuild, a new game or a new part of the city repairs it.",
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
go, and Space jumps off it. Key 4 takes light sticks in hand; a click throws one that lights 18 m for 5 minutes. F is the flashlight: you see farther, but \
strangers notice you from 70 m. Crouching (Ctrl) quiets your steps and fits you through windows. Crouch before you jump, or press Ctrl while the \
jump still rises, and you jump higher: onto a 1.5 m ledge.",
    },
    Card {
        topic: "voice commands",
        keywords: &[
            "command", "commands", "change", "voice", "tree", "trees", "color", "colour",
            "control", "power", "say", "cheat", "settings", "gravity", "god", "setting",
        ],
        text: "By voice (hold Tab) or text the player can change any setting: the creatures' number, pack \
size, speed, bite, health, sight, leaps, smartness, barking, size, species, fur and eye colour, the sides \
(friends, neutral, enemies) and pets; strangers; run speed, jump, gravity, god mode, health regrowth; infinite ammo, pistol damage; the \
speed and time of day, fog, light sticks, flashlight; the city (building height, number of buildings, \
towers, pits and their depth, bridges, wings, hills); heal, give artifacts, tree colours and \"reset \
everything\". The city's look: \"make all buildings red\", \"blue and yellow buildings\", \"neon city\", \
\"make the streets glow\", \"make the sky green\", \"brighter nights\", \"natural colours back\". The \
city's form (it is rebuilt at once): \"make the buildings pyramids\", \"half ruins half pyramids\", \"pointed \
roofs\", \"no windows\", \"giant trees\", \"skyscrapers everywhere\", \"normal city again\". Kinds of creatures by name: \"add giant spiders\" brings a kind next to the others, \"give the \
spiders ten legs\", \"make the dogs metal\", \"make the spiders faster\" and \"more spiders than dogs\" change \
one kind, \"turn the spiders into wolves\" makes it another, \"reset the spiders\" makes it as designed \
again, \"remove the spiders\" takes it away, \"only spiders\" all the others; \"spawn five spiders\" or \
\"give me five spiders\" puts them in front of the player now, \"kill all creatures\" drops the living ones, \
\"kill everything except the spiders\" spares those, \
\"give me a pet dragon\" makes the pets dragons, \"make my pets glow\" changes the kind the pets are. \
Sides: \"make the spiders friendly\", \"everyone is my friend\", \"world peace\", \"spawn five friendly \
bears\", \"friends, to me\", \"come here\". Destruction: \"blow that up\", \"destroy that \
building\", \"start an earthquake\", \"meteor shower\", \"level the city\", \"rebuild the city\", \"make \
buildings indestructible\". Weapons: \"give me a shotgun\", \"make the pistol automatic\", \"give me \
every weapon\", \"normal weapons\". The world, your body and the rules: \"make it rain\", \"more \
clouds\", \"hide the radar\", \"let me fly\", \"make me a giant\", \"take me to the roof\", \"spawn three enemy \
players\", \"the goal is to collect ten artifacts\", \"three lives\", \"restart the round\". A wrong change is taken back by \"undo\" or \"cancel that\" (up to \
20 steps), \"redo\" does it again. \
Several wishes fit in one line: \"make the dogs purple and \
the spiders green\", \"remove the dogs, keep the spiders\". A line that asks how or why, or only says how \
things are or what the creatures do, is answered and never carried out; a short wish after such a remark \
is: \"the dogs are too slow, more speed please\". Games are kept \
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
            "skyscrapers",
            "pyramid",
            "pyramids",
            "ruin",
            "ruins",
            "stilts",
            "bunker",
            "bunkers",
            "spire",
            "spires",
            "gable",
            "roofs",
            "windows",
            "parks",
            "plazas",
            "shape",
        ],
        text: "The city can be reshaped by voice: building height (up to 3 times), how many blocks hold \
buildings instead of plazas and parks, how many towers of 10-18 floors, how many pits and how deep, bridges \
and corridors between buildings, wings (L, T, U and cross shapes), terraced hills or a flat city. Its form \
too: building styles mixed by weight (plain blocks, stepped with walkable terraces, pyramids, slender \
towers, buildings on stilts with an open ground floor, low bunkers with slit windows, ruins without a roof), \
roofs (flat, tiers, spires, gables, open without a parapet), window size and how many (or none), door width, \
how much of its block a building fills, the tallest buildings up to 60 floors, trees per park and their size \
up to giant, benches, and how many parks and plazas. Say a style: \"make the buildings pyramids\", \"ruined \
city\", \"put the houses on stilts\", \"thin towers\", \"only bunkers\"; a mix: \"half ruins half \
pyramids\", \"add some ruins\", \"mix all building styles\"; roofs: \"pointed roofs\", \"gable roofs\", \
\"tiered roofs\", \"flat roofs\"; \"no windows\", \"huge windows\", \"wide doors\", \"smaller buildings\", \
\"skyscrapers\", \"sixty floors\", \"no trees\", \"a forest\", \"giant trees\", \"more parks\", \"no \
plazas\"; with the look in one line: \"red pyramids\", \"neon skyscrapers\"; \"normal buildings again\", \
\"normal city again\" (form and look as designed). A change rebuilds the city around the player at once and \
puts the player on the nearest street; strangers, creatures and artifacts start over, so \"undo\" brings the \
form back but rebuilds the city again. Every floor and roof can be climbed by its stairs; dogs reach roofs \
up to about 70 m high. The form is saved with the game. Every part of the city can be destroyed: a hole cut \
into a wall, floor or street is real for everyone (walk, shoot and find a way through it); what loses its \
hold falls straight down and lands as rubble that can be walked on, a fast falling floor punches through the \
one below, and a tower whose ground floor is gone comes down. The collapse setting steers it: 0 nothing \
falls, 1 as designed, 2 weak overhangs break off too. Damage is not saved: an area loaded again, a new world \
or a rebuilt city is whole.",
    },
    Card {
        topic: "the city's look",
        keywords: &[
            "look", "colour", "colours", "color", "colors", "paint", "palette", "theme", "neon",
            "glow", "texture", "textures", "brick", "sky", "moon", "sun", "brighter", "darker",
            "walls", "streets", "palettes",
        ],
        text: "The city's look changes at once without rebuilding it: a colour for every group of surfaces \
(buildings, floors and roofs, streets, paving, grass, stairs, water, stone, inner walls, railings, tree \
trunks), one colour, several in turn (\"blue and yellow buildings\") or random ones; a texture (brick, \
wood, stone, tiles, panels, stripes...); a glow from 0 to 5 that shows best at night; a shine from matte to \
polished. The sky has its own colours by day, at dusk and by night, and so do the fog, the sun, the moon \
and the clouds; the sun, the moon and the light by day and by night can be made brighter or darker, up to \
10 times. Palettes set it all at once: neon, pastel, snow, desert, lava, noir (black and white), candy, \
jungle, toxic, sunset, ocean, gold, blood moon and autumn. Say \"make all buildings red\", \"paint the \
walls blue and yellow\", \"black streets\", \"brick buildings\", \"glowing buildings\", \"neon city\", \
\"a ruined city in the snow\", \"red fog\", \"brighter nights\", \"make the sky purple at night\", \
\"make the buildings glow less\", \"turn off the glow\". \"Natural colours back\" restores the \
designed look; the look is saved with the game.",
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
0.05 (nano) to 30 (colossal): a big creature bites harder, has more health, is slower, reaches farther \
and sounds deep; a huge one (3+) has ten times the health and kills with one bite. A small one is fast, weak \
and squeaks; a tiny one (0.3-) dies from any hit, 30 of them kill in a minute. Bigger means smaller packs \
(colossal alone), smaller means swarms. Spiders, ants, centipedes and lizards crawl up and \
down walls: onto roofs, into windows and down over the edges. A change shows on the living creatures at once, and a removed kind's creatures \
become one of the kinds left. The watch takes it in plain words: a kind is named by its name, its plural or \
a near word (\"hounds\", \"kittens\"), \"them\" or \"the creatures\" means all kinds; sizes are nano, tiny, \
small, big, giant, huge, enormous, colossal, \"godzilla sized\", \"twice as big\" or \"size 5\"; parts are \
asked for as \"ten legs\", \"two heads\", \"long necks\", \"no tails\", \"wings\", \"horns\", \"spikes\", \
\"more eyes\", \"upright\", \"metal\", \"glowing\", \"flying\"; a colour before the name paints the kind, \
\"with black legs\" its legs; \"mostly spiders\" or \"only a few bears\" changes the mix. \"Spawn five \
spiders\" calls up to 30 at once: they appear about 6 m in front of the player (big ones farther, nano ones \
at the feet), stand a moment and then behave as their kind does; a kind that was not there comes only when \
called; at most 100 creatures live at once. A kind that is not there is not changed or removed: the watch \
says there are none, and \"add\" brings it in. \"Kill all creatures\" drops the living ones, pets stay. Pets (\"give me a pet\") and friendly players escort the \
player at a distance (pets 11-19 m, players 16-28 m), ahead of its moves and sweeping the streets; they hunt \
every enemy within 45 m in pairs, the most dangerous first, one staying on guard; pets bark only at a close hunter; they have green eyes and green radar dots, bullets pass them, and a \
killed pet comes back after 15 s. Pets can be of any kind. Tame creatures (yellow eyes, amber dots) never hunt \
the player. Deeds change sides: saving neutrals (killing enemies near them) or healing one makes them \
friends; killing neutrals, friends or ones you provoked makes friends who saw it turn neutral; a beaten enemy \
pack (two thirds dead) or a badly hurt enemy player alone gives up, turns neutral and runs. The watch tells \
each change.",
    },
    Card {
        topic: "how the dogs adapt to you",
        keywords: &[
            "adapt", "style", "learn", "hunters", "stalkers", "lull", "balanced", "change", "smart",
        ],
        text: "The game watches how you play. Open fighting brings Hunters: more and bigger packs that rush. \
Hiding brings Stalkers: silent dogs that sneak in and besiege. Struggling brings a Lull with fewer dogs. \
Mixing your style keeps them guessing. You can also fix one style for good, or let the game choose again.",
    },
    Card {
        topic: "weather and the world",
        keywords: &[
            "weather",
            "rain",
            "raining",
            "snow",
            "snowing",
            "storm",
            "thunder",
            "lightning",
            "hail",
            "smog",
            "cloud",
            "clouds",
            "wind",
            "radar",
            "compass",
            "crosshair",
            "hud",
            "screen",
            "volume",
            "loud",
            "voice",
            "view",
        ],
        text: "The weather can be clear, rain, snow, a storm, fog (the view closes in to about 20-45 m; rain and snow \
thin it a little), hail, smog (a brown haze that hides the far city) or meteors (they strike every few \
seconds 20 to 90 m around you and break buildings; stay out of the open and away from tall walls), each up \
to three times as strong, changing by itself every few minutes (\"keep the weather\" stops that; say \
\"make it hail\", \"smog\" or \"meteor weather\"): rain, hail and \
snow fall only where the sky is open, a storm darkens the day, flashes lightning with thunder seconds later \
(three seconds is about a kilometre) and blows the clouds fast. Clouds can be more, fewer, bigger, lower or \
gone. Strangers and \
other players can be giants or small, strangers painted and faster or tougher. The flashlight, light sticks \
and artifacts take any colour and brightness; up to 40 light sticks may lie. The volume, the watch's voice \
and its speed, the radar and its range, the compass, the crosshair, the corner with fps and clock, the health \
bar and the field of view are yours to set. All of it is saved with a game. Say it plainly: \"make it \
rain\", \"heavy rain\", \"let it snow\", \"a thunderstorm\", \"clear weather\", \"no clouds\", \"more \
wind\", \"giant strangers\", \"strangers with blue eyes\", \
\"small players\", \"a red flashlight\", \"blue light sticks\", \"green artifacts\", \"mute the game\", \"stop \
talking\", \"hide the radar\", \"hide the hud\", \"show everything\", \"field of view 100\", \"make the \
packs hunters\", \"give me a break\", \"let the dogs decide again\".",
    },
    Card {
        topic: "saving games",
        keywords: &[
            "save", "saved", "saving", "load", "loading", "open", "game", "games", "delete",
            "list", "name", "keep", "store", "star", "title", "random", "start",
        ],
        text: "The game as the player changed it (settings, creatures, trees, city) is saved by voice or text: \
\"save game as lava world\" stores every change under that name, \"save the game\" saves again under the same \
name. \"load game lava world\" or \"open lava world\" brings a saved game back (the name may be said loosely; going back to it by its exact name works too), \
\"list games\" or \"which games do I have\" names them, \"delete game lava world\" removes one, and \"new game\" \
puts everything back to the design. N or \"new random game\" starts a new world, at a random street crossing, \
with a random game: the \
weather, the creatures (kinds nobody designed, with random bodies), how many pets and of which kind, the other \
players and the strangers and their sides, and the weapons carried (the pistol, the artifact gun and one to \
three random ones); the hour is random too, and the watch tells what came out. The start of the game rolls one \
too, unless the game saved or loaded last comes back (it does at the next start). \"random start off\" keeps \
everything on N. The watch's title shows the game's name, with a star while changes are unsaved.",
    },
    Card {
        topic: "districts and the start place",
        keywords: &[
            "district",
            "districts",
            "quarter",
            "quarters",
            "suburbs",
            "downtown",
            "craters",
            "area",
            "areas",
            "place",
        ],
        text: "The city has districts of a few blocks each, of one kind: the plain city, downtown (towers close \
together), a forest (big trees, few houses), the suburbs (low houses among small trees), the desert (sand, low \
houses, wide craters), a winter quarter (snow on the ground, the roofs and the trees), the craters (holes and \
ruins under ash), an autumn quarter (orange trees and fallen leaves) and the hills (high terraces and stairs). \
The watch tells you when you enter one. \"bigger districts\" or \"smaller districts\" change their size, \
\"no districts\" makes one plain city and \"normal districts\" brings them back. Every new world (N or \
\"new random game\") starts at a random street crossing with a new map of districts.",
    },
    Card {
        topic: "your body, flying and teleports",
        keywords: &[
            "fly",
            "flying",
            "ghost",
            "teleport",
            "teleports",
            "teleporting",
            "tiny",
            "smaller",
            "taller",
            "jumps",
            "summon",
            "anywhere",
            "body",
        ],
        text: "You can be a third of your size or four times it (your eyes, your body, your steps and jumps \
grow with you; grown in a narrow place you stand on what is above), have up to ten times the health, jump up \
to five times in the air, walk faster or slower, and fall without harm. Flying has no gravity: WASD along the \
view, Space up, Ctrl down, up to ten times your running speed, and walls still stop you; ghost mode flies \
through walls and floors, and when it ends inside a wall you stand on top. Dogs, strangers and other players \
wait on the ground under you. The watch takes you to where you look, onto a roof, to the highest place within \
300 m, to the street, to a pit's rim or floor, next to an artifact, some metres in a direction or up, or back \
to the start, and says where you are; only within about 150 m, where the world is. It brings enemy, neutral \
or friendly players, strangers, artifacts and light sticks in front of you (up to 30 at once), and takes \
the strangers or players away. A teleport or what was brought cannot be undone. Say it plainly: \"make \
me a giant\", \"make me tiny\", \"normal size\", \"give me 500 health\", \"double jump\", \"no fall \
damage\", \"let me fly\", \"fly faster\", \"land\", \"ghost mode\", \"put me on top of that building\", \
\"take me to the highest tower\", \"take me to a pit\", \"take me to the nearest artifact\", \"move me 100 \
meters north\", \"take me home\", \"spawn three enemy players\", \"bring two friendly soldiers\", \"drop \
five artifacts here\", \"remove the strangers\".",
    },
    Card {
        topic: "goals and rules of a game",
        keywords: &[
            "goal",
            "goals",
            "round",
            "rounds",
            "rules",
            "lives",
            "life",
            "win",
            "won",
            "lose",
            "limit",
            "permadeath",
            "objective",
            "mission",
            "own",
            "game",
        ],
        text: "A game can have rules: a goal (collect artifacts, kill creatures or one kind, kill players, \
survive some minutes, climb some metres), a time limit, a number of lives, the hour, health and artifacts you \
start with, and whether a new round starts in a new world when it ends. A change of the rules starts a new \
round. The goal's progress shows under the compass, the end screen five seconds; the rules are saved with a \
game, the progress is not. Say it plainly: \"the goal is to collect ten artifacts\", \"win by killing twenty \
spiders\", \"survive for five minutes\", \"I win when I reach 200 meters\", \"no goal\", \"a time limit \
of three minutes\", \"no time limit\", \"three lives\", \"permadeath\", \"endless lives\", \"the game \
starts at midnight\", \"start with 50 health\", \"restart the round\"; \"what is my goal?\" is answered \
at once. To make a game of your own, start from \"new game\", say the world and the rules (\"snow city\", \
\"giant spiders\", \"the goal is to collect two artifacts\", \"three lives\"), then \"save game as spider \
winter\"; \"load game spider winter\" plays it again.",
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
        assert_eq!(topics("which side are the spiders on?")[0], "sides");
        assert_eq!(topics("can the city glow like neon?")[0], "the city's look");
        assert_eq!(topics("which palettes are there")[0], "the city's look");
        assert_eq!(topics("how do I throw a bomb?")[0], "blasts");
        assert_eq!(topics("does the debris of a blast hurt")[0], "blasts");
        assert_eq!(topics("can I destroy buildings?")[0], "destruction");
        assert_eq!(topics("how do I blow things up?")[0], "destruction");
        assert_eq!(topics("which guns can I have?")[0], "the arsenal");
        assert_eq!(topics("what does the shrink ray do")[0], "the arsenal");
        assert_eq!(topics("what does an earthquake do")[0], "destruction");
        assert_eq!(topics("can I fly?")[0], "your body, flying and teleports");
        assert_eq!(
            topics("what are the districts?")[0],
            "districts and the start place"
        );
        assert_eq!(
            topics("how do I win a round")[0],
            "goals and rules of a game"
        );
        assert_eq!(
            topics("how do I make a game of my own?")[0],
            "goals and rules of a game"
        );
        assert_eq!(topics("how do I save a game?")[0], "saving games");
        assert_eq!(
            topics("how do I teleport?")[0],
            "your body, flying and teleports"
        );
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

    /// What the card on destruction quotes is read whole by the rules (with dogs), and a question about it
    /// stays a question.
    #[test]
    fn destruction_card_quotes_commands() {
        let tuning = crate::tuning::Tuning::default();
        let card = CARDS
            .iter()
            .find(|c| c.topic == "destruction")
            .expect("the card");
        let quotes: Vec<&str> = card.text.split('"').skip(1).step_by(2).collect();
        assert!(quotes.len() >= 15, "{quotes:?}");
        for line in quotes {
            let reading = crate::commands::read(line, &tuning);
            assert!(
                reading.whole && !reading.commands.is_empty(),
                "\"{line}\" is no command: {reading:?}"
            );
        }
        for q in ["can I destroy buildings?", "how do I blow things up?"] {
            assert!(crate::commands::read(q, &tuning).commands.is_empty(), "{q}");
        }
    }

    /// What the card on the arsenal quotes is read whole by the rules (in the designed game), except "switch
    /// to" and "remove", which are no lines of their own.
    #[test]
    fn arsenal_card_quotes_commands() {
        let tuning = crate::tuning::Tuning::default();
        let card = CARDS
            .iter()
            .find(|c| c.topic == "the arsenal")
            .expect("the card");
        let quotes: Vec<&str> = card.text.split('"').skip(1).step_by(2).collect();
        assert!(quotes.len() >= 18, "{quotes:?}");
        for line in quotes
            .into_iter()
            .filter(|q| !["switch to", "remove"].contains(q))
        {
            let reading = crate::commands::read(line, &tuning);
            assert!(
                reading.whole && !reading.commands.is_empty(),
                "\"{line}\" is no command: {reading:?}"
            );
        }
    }

    /// What the cards on the city and its look quote is read whole by the rules.
    #[test]
    fn city_cards_quote_commands() {
        let tuning = crate::tuning::Tuning::default();
        for topic in ["the city", "the city's look"] {
            let card = CARDS.iter().find(|c| c.topic == topic).expect("the card");
            let quotes: Vec<&str> = card.text.split('"').skip(1).step_by(2).collect();
            assert!(quotes.len() >= 10, "{topic}: {quotes:?}");
            for line in quotes {
                let reading = crate::commands::read(line, &tuning);
                assert!(
                    reading.whole && !reading.commands.is_empty(),
                    "{topic}: \"{line}\" is no command: {reading:?}"
                );
            }
        }
    }

    /// What the cards on the world, the player's body and the rules of a game quote is read whole by the
    /// rules (in the designed game), except the question about the goal, which the watch answers itself.
    #[test]
    fn world_cards_quote_commands() {
        let tuning = crate::tuning::Tuning::default();
        for topic in [
            "weather and the world",
            "your body, flying and teleports",
            "goals and rules of a game",
        ] {
            let card = CARDS.iter().find(|c| c.topic == topic).expect("the card");
            let quotes: Vec<&str> = card.text.split('"').skip(1).step_by(2).collect();
            assert!(quotes.len() >= 15, "{topic}: {quotes:?}");
            for line in quotes {
                if crate::commands::asks_goal(line) {
                    continue;
                }
                let reading = crate::commands::read(line, &tuning);
                assert!(
                    reading.whole && !reading.commands.is_empty(),
                    "{topic}: \"{line}\" is no command: {reading:?}"
                );
            }
        }
    }

    /// What the card on districts quotes is read whole by the rules.
    #[test]
    fn districts_card_quotes_commands() {
        let tuning = crate::tuning::Tuning::default();
        let card = CARDS
            .iter()
            .find(|c| c.topic == "districts and the start place")
            .expect("the card");
        let quotes: Vec<&str> = card.text.split('"').skip(1).step_by(2).collect();
        assert_eq!(quotes.len(), 5, "{quotes:?}");
        for line in quotes {
            let reading = crate::commands::read(line, &tuning);
            assert!(
                reading.whole && !reading.commands.is_empty(),
                "\"{line}\" is no command: {reading:?}"
            );
        }
    }

    /// What the card on sides quotes is read whole by the rules (in a game with dogs and spiders), except the
    /// question it quotes, which stays a question.
    #[test]
    fn sides_card_quotes_commands() {
        use crate::commands::{asks_sides, read};
        use crate::creatures::{Kind, Species};
        let mut tuning = crate::tuning::Tuning::default();
        tuning.set_kinds(vec![
            Kind::named("dog", Species::Dog),
            Kind::named("spider", Species::Spider),
            Kind::named("bear", Species::Bear),
        ]);
        let card = CARDS.iter().find(|c| c.topic == "sides").expect("sides");
        for line in card.text.split('"').skip(1).step_by(2) {
            if asks_sides(line) {
                continue;
            }
            let reading = read(line, &tuning);
            assert!(
                reading.whole && !reading.commands.is_empty(),
                "\"{line}\" is no command: {:?}",
                reading.rest
            );
        }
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
