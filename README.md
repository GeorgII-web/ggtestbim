# ggtestbim

3D game in Rust (Bevy). Build and run on Windows from WSL: `scripts/run-win.sh` (see `AGENTS.md`).

Endless procedural city: new chunks appear ahead, old ones vanish behind, and coming back builds something new.
Clouds drift overhead, things change behind your back, and someone watches from the windows.

Controls: WASD move (runs fast), Shift walk, Ctrl crouch (crouch + jump to climb through windows), Space jump, mouse look, click to grab the mouse, Esc to release it, R to reload, N for a new world, F2 for the render resolution. While flying (ask the watch to let you fly; ghost mode flies through walls): WASD along the view, Space up, Ctrl down.

The watch (Enter to type, hold Tab to talk) changes the game and keeps it: "save game as lava world", "save the game",
"load game lava world" (or "open lava world", "bring back my lava world"), "list games", "delete game lava world", "new game". The game saved or
loaded last comes back at the next start; saved games are JSON files in `%LOCALAPPDATA%\ggtestbim\games`.

Creatures are made by words too, several kinds at once: "add giant spiders", "give the spiders ten legs", "dogs with
two heads", "make the dogs metal", "make the bears stand upright", "purple spiders with black legs", "make the
spiders faster", "more spiders than dogs", "remove the spiders". Sizes go from nano to colossal ("godzilla sized",
"size 5", "twice as big"). "Spawn five spiders" or "give me five spiders" puts them in front of you at once (at most
100 creatures live), "kill all creatures" drops the living ones, "give me a pet dragon" makes your pets dragons.
Two wishes fit in one line ("make the dogs purple and the spiders green"); "turn the spiders into wolves", "only
spiders" and "reset the spiders" change the mix. A question ("how do I add spiders?") or a remark ("the dogs are
too fast") never changes the game.
Creatures with wings fly (every bird does): they rise over the houses, follow you up onto a roof and down again,
and rest on rooftops between flights.

Sides: creatures and other players are friends, neutral or enemies. "Make the spiders friendly", "make
the dogs neutral", "half of the spiders are friendly", "make the players neutral", "everyone is my friend", "world
peace", "war", "spawn five friendly bears", "spawn four bears on my side", "give me a friendly dragon", "add friendly
cats", "make the bears friendly and everyone else neutral", "friendly fire off"; "kill the enemies" kills only the
hostile ones. "Friends, to me", "come here", "protect me" or "everybody help me" calls the friends within 150 m to you; "who is on my side?" tells you. "Undo" (or "cancel that")
and "redo" step through the last 20 changes.

Friendly fire is on: your shots and blasts hurt friends, and you can kill them. A friend minds how often and how
hard you hit it: one shot is let pass (a player shouts "Check your fire!", a pack warns you on the watch at the
second), a few more on purpose, fewer when they hurt a lot, turn it against you for good ("Traitor!"). Its anger
cools in about 20 s. A blast that hurts enemies too is forgiven (it counts a tenth), and a friend killed by it is
no murder; a friend killed on purpose is, and the friends who see it turn away from you.

Other players fight as teams: each has a role (soldier, tank with helmet and vest, medic with a red cross who
heals the team, sniper with a long barrel, scout with a cap), its own health, speed, aim and weapon. They fight
from behind walls and trees, step out only to shoot and hide again, keep apart from each other, get out of
your crosshair when you aim at them, fall back and regroup when one falls, and pick up weapons, ammo boxes,
health packs and artifacts; the fallen drop their weapon. A sniper keeps far and high, backs away when you come
close and draws its pistol then. They talk, each in a voice of its own:
enemies yell when they spot you, call on you to surrender, shout "Reloading!", "Man down!" or "Fall back!"; a
friend reports over the radio what you cannot see ("Enemy sniper to the north, 125 meters!"). The shouts show as
subtitles too; "stop talking" silences them with the watch.

Creatures and other players come spread over the city, not bunched round you. The ones you leave far behind
are remembered: come back and they are where you left them, as they were (the houses there may be new).

The city by words: its look ("make all buildings red", "brick buildings", "make the streets glow", "purple nights",
"neon city", "lava world") and its form ("make the buildings pyramids", "put the houses on stilts", "turn the city
into ruins", "only bunkers", "slender towers everywhere", "half ruins half pyramids", "mix all building styles",
"pointed roofs", "gable roofs", "no windows", "huge windows", "wide doors", "smaller buildings", "skyscrapers
everywhere", "sixty floors", "a forest", "giant trees", "no parks", "more plazas"), also both in one line ("red
pyramids", "a ruined city in the snow", "neon skyscrapers"). A change of the form rebuilds the city around you;
"normal buildings again" and "normal city again" bring the design back: a mix of plain blocks (often with wings:
L, T and U shapes), stepped towers, pyramids, slender towers and houses on stilts, with flat, tiered, spired, gabled
and open roofs, and balconies stacked up the façades ("more balconies", "no balconies"). "Only blocks" with "flat
roofs" and "no balconies" gives the old plain city.
The parks grow trees of every kind: low bushes, round crowns, slim columns, layered pines, flat umbrellas and now
and then a mega tree over 10 m high, each its own size, in many greens and here and there autumn colours, pink or
white blossom and copper.

The city can be destroyed: B throws a bomb where you look (it blasts after 1.5 s), the artifact gun (2) blasts a
hole where it hits, and creatures from size 5 smash through the buildings they walk into. A blast cuts a blocky hole
into walls, floors and streets, throws debris and hurts and pushes everything near (not behind cover); what loses
its hold falls and lands as rubble. A building that loses one side of its foot tips over: a tall one grinds its
foot on the street as it goes, crushes the building it leans on and cracks in two there (the top folds over the
neighbour), a very tall one also snaps in the middle by itself, and a blast into a falling building breaks it
apart in the air (the pieces fly on, turning, and smash what they land on). Whatever lies or stands on it,
weapons, supplies, artifacts, creatures and other players, alive or dead, falls down with it, and what a falling
building hits is hurt by how fast that part of it moves: crushed from above, knocked away from the side (the top of a
toppling tower kills, its foot only bruises). Damage is not saved: a rebuilt
or newly loaded part of the city is whole again.

Destruction by words, aimed where you look: "blow that up", "a huge explosion over there", "ten meter explosion",
"destroy that building", "start an earthquake", "meteor shower", "drop a meteor on that building", "blow up the
spiders", "level the city", "rebuild the city". Its settings: "make buildings indestructible", "bigger explosions",
"more debris", "debris stays longer", "nothing collapses", "weak buildings", "explosive bullets", "explosions do
not hurt me", "big creatures smash buildings", "moon gravity". Undo never brings damage back;
"rebuild the city" does.

Weapons: keys 1 to 9 draw the weapon on that key (pressed again, the next one on it); as designed the pistol is on 1
and the artifact gun on 2, and 4 throws a light stick unless a weapon is put there. Left click shoots, holding it
fires an automatic weapon or a beam, R reloads. You can carry up to 12 weapons (shotgun, rifle, sniper, minigun,
smg, revolver, rocket launcher, grenade launcher, laser, plasma gun, cannon, sword, club, friend ray, rage ray,
shrink and growth rays, push gun, healing gun) and change any of their numbers; the arsenal, the weapon in hand and
the other players' weapon are part of the saved game.

The optic (right click, wheel zooms) grows with the pink scope boxes lying around: each adds a module, picked at
random. V switches the view through the plain one and the visions it has: night vision (bright and green), heat
vision (warm bodies glow orange; cold-blooded ones such as spiders, snakes, lizards and robots are not seen at all)
and x-ray (every body as a box in its side's colour, through walls). The target readout shows what is under the
crosshair: its picture, side, health and numbers, and how far it is. A new world takes the modules away.

Weapons by words: "give me a rocket launcher", "give me a laser on key 5", "give me every weapon", "switch to the
shotgun", "next weapon", "remove the shotgun", "take my weapons away", "only the sword". Changes of a weapon by name
or of the one in hand ("my gun", "it"): "make the pistol automatic", "pistol with 50 rounds", "make the shotgun fire
20 pellets", "double the rifle damage", "fire twice as fast", "instant reload", "reload in half a second", "no
recoil", "no spread", "longer range", "my gun shoots grenades", "explosive bullets for the rifle", "bigger
explosions for the rocket launcher", "rockets that follow the creatures", "bouncing grenades", "three barrels",
"make the rifle red", "put a scope on the pistol", "a quieter pistol", "make my gun kill with one shot", "bullets go
through creatures", "endless ammo for the minigun", "burst of three". Effects: "a gun that makes creatures
friendly", "shrink ray", "growth ray", "a gun that pushes things away", "healing gun". Named weapons: "create a gun
called shredder: a minigun with explosive bullets and three barrels", "rename the pistol to old faithful". "Reset
the pistol" and "normal weapons" bring the design back; "give the other players shotguns" arms them, "players use
pistols again" takes it back. A weapon you do not carry is answered ("You carry no shotgun.").

The world by words: "make it rain", "heavy rain", "let it snow", "a thunderstorm", "clear weather", "sunny", "more
clouds", "no clouds", "low clouds", "more wind"; "giant players",
"small players"; "a red flashlight", "a brighter flashlight", "blue
light sticks", "more light sticks at once", "green artifacts", "more artifacts in the pits"; "louder", "half
volume", "mute the game", "stop talking", "speak slower", "hide the radar", "bigger radar range", "no crosshair",
"hide the hud", "show everything", "field of view 100"; "make the packs hunters", "give me a break", "let the dogs
decide again".

You by words: "make me a giant", "make me tiny", "normal size", "give me 500 health", "double jump", "no fall
damage", "let me fly" (Space up, Ctrl down), "fly faster", "land", "ghost mode", "put me on top of that building",
"take me to the highest tower", "put me on the street", "take me to a pit", "take me to the nearest artifact",
"move me 100 meters north", "take me home"; "spawn three enemy players", "bring two friendly soldiers", "spawn a
rival", "drop five artifacts here", "remove the soldiers", "kill all
players". A teleport or what came or went cannot be undone.

A game of your own: "the goal is to collect ten artifacts", "win by killing twenty spiders", "survive for five
minutes", "I win when I reach 200 meters", "a time limit of three minutes", "three lives", "permadeath", "endless
lives", "the game starts at midnight", "start with 50 health", "restart the round", "no goal"; "what is my goal?"
tells you. For example: "new game", "snow city", "giant spiders", "the goal is to collect two artifacts", "three
lives", "save game as spider winter"; "load game spider winter" plays it again.

Arguments: `--seed <n>` starts in the same world every time; `--script <file>` plays a script with nobody at the
keyboard (hidden window, no sound) and writes a log next to it (`step0.txt` → `step0.log`) that ends with
`RESULT: ok` or `RESULT: failed (n)`; the exit code is 0 or 1.
`scripts/play-script.sh scripts/smoke/step0.txt` builds the game, plays the script and prints the log (see `AGENTS.md`).
