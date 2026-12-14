#!/usr/bin/env bash
# Whether the machine is busy with another copy of the game: a ggtestbim.exe running from any folder but
# C:\dev\ggtestbim-smoke (the scripted runs' own). Exit code 0 when busy (and its folders printed), 1 when
# not. Only looks; never stops or touches that process. Used by scripts/play-script.sh (`--busy`) and the
# gates (GGTESTBIM_BUSY=1 for the tests).
paths=$(powershell.exe -NoProfile -NonInteractive -Command \
    "Get-Process ggtestbim -ErrorAction SilentlyContinue | ForEach-Object { if (\$_.Path) { \$_.Path } else { 'unknown' } }" \
    2>/dev/null | tr -d '\r')
others=$(printf '%s\n' "$paths" | grep -v '^$' | grep -vi '^C:\\dev\\ggtestbim-smoke\\')
if [ -n "$others" ]; then
    printf 'busy: %s\n' "$others"
    exit 0
fi
exit 1
