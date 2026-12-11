# ggtestbim

3D game in Rust (Bevy). Build and run on Windows from WSL: `scripts/run-win.sh` (see `AGENTS.md`).

Endless procedural city: new chunks appear ahead, old ones vanish behind, and coming back builds something new.
Cars drive the streets, clouds drift overhead, things change behind your back, and someone watches from the windows.

Controls: WASD move (runs fast), Shift walk, Ctrl crouch (crouch + jump to climb through windows), Space jump, mouse look, click to grab the mouse, Esc to release it, R for a new world.

The watch (Enter to type, hold Tab to talk) changes the game and keeps it: "save game as lava world", "save the game",
"load game lava world" (or "open lava world"), "list games", "delete game lava world", "new game". The game saved or
loaded last comes back at the next start; saved games are JSON files in `%LOCALAPPDATA%\ggtestbim\games`.

Arguments: `--seed <n>` starts in the same world every time; `--script <file>` plays a script with nobody at the
keyboard (hidden window, no sound) and writes a log next to it (`step0.txt` → `step0.log`) that ends with
`RESULT: ok` or `RESULT: failed (n)`; the exit code is 0 or 1.
`scripts/play-script.sh scripts/smoke/step0.txt` builds the game, plays the script and prints the log (see `AGENTS.md`).
