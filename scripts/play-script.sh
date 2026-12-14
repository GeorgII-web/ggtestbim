#!/usr/bin/env bash
# Plays scripted game runs (src/script.rs) in the real game on Windows with nobody at the keyboard: hidden
# window, no sound, no mouse grab, AI off. Builds the debug exe, copies it to C:\dev\ggtestbim-smoke when it
# changed (a running copy cannot be replaced; two scripts may run at once from two shells), runs each script
# there in a folder of its own, brings its log and screenshots back to var/smoke-out/<script name>/ and prints
# the log. Exit code 1 when a run failed, 2 when a script is missing. When another copy of the game runs
# (scripts/busy.sh) the runs get `--busy`: a frame rate that falls short is logged as SKIP, not FAIL.
# Usage: scripts/play-script.sh <file>...        (the scripts of the steps live in scripts/smoke/*.txt)
set -uo pipefail
if [ $# -eq 0 ]; then
    echo "usage: scripts/play-script.sh <script file>..." >&2
    exit 2
fi
scripts=()
for f in "$@"; do
    if [ ! -f "$f" ]; then
        echo "no script $f" >&2
        exit 2
    fi
    scripts+=("$(realpath "$f")")
done
cd "$(dirname "$0")/.."

out=$(scripts/cargo-gnu.sh build 2>&1)
if [ $? -ne 0 ]; then
    echo "$out" | grep -vE '^\s*(Compiling|Checking|Blocking)' | tail -60
    echo "BUILD FAILED"
    exit 1
fi
exe=target/x86_64-pc-windows-gnu/debug/ggtestbim.exe
dest=/mnt/c/dev/ggtestbim-smoke
mkdir -p "$dest"
# Changed: by the checksum noted at the last copy (reading the copy back from the Windows drive takes half a
# minute).
sum=$(sha256sum < "$exe")
if [ ! -f "$dest/ggtestbim.exe" ] || [ "$sum" != "$(cat "$dest/ggtestbim.exe.sha256" 2>/dev/null)" ]; then
    if ! cp "$exe" "$dest/ggtestbim.exe"; then
        echo "cannot replace $dest/ggtestbim.exe: a scripted run of an older build is still going" >&2
        exit 1
    fi
    echo "$sum" > "$dest/ggtestbim.exe.sha256"
fi

fail=0
# Another copy of the game takes cores and the GPU: a frame rate that falls short is then only skipped.
busy=()
if scripts/busy.sh; then
    busy=(--busy)
    echo "the machine is busy with another game: frame rates are only checked loosely (--busy)"
fi
for script in "${scripts[@]}"; do
    file=$(basename "$script")
    name="${file%.*}"
    run="$dest/$name"
    back="var/smoke-out/$name"
    mkdir -p "$run" "$back"
    cp "$script" "$run/$file"
    # An old log must not pass for this run's when the game does not get to write one.
    : > "$run/$name.log"
    echo "== $name"
    # The game ends by itself (its watchdog after 185 s at the latest); the timeout is a last resort.
    (cd "$dest" && timeout 240 ./ggtestbim.exe --script "$name/$file" "${busy[@]}") > "$back/$name.out" 2>&1
    code=$?
    cp "$run/$name.log" "$back/"
    cat "$back/$name.log"
    # The screenshots of this run: the ones its log says it saved.
    for png in $(grep -o 'saved [A-Za-z0-9_-]*\.png' "$back/$name.log" | cut -d' ' -f2); do
        cp "$run/$png" "$back/" && echo "screenshot: $back/$png"
    done
    if [ $code -ne 0 ] || [ "$(tail -n 1 "$back/$name.log")" != "RESULT: ok" ]; then
        echo "$name FAILED (exit code $code); the game's own output is in $back/$name.out:"
        tail -n 15 "$back/$name.out"
        fail=1
    fi
done
exit $fail
