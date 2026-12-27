#!/usr/bin/env bash
# Modified by itsjkb on 26 December 2026. Changed from jwilkins/booth; see the git history.
#
# Re-take the pictures in the READMEs.
#
# The window is photographed rather than described, so every change to it makes
# the pictures a little more wrong, and there is no way to tell by looking at a
# diff. This is the answer: one command, a fixed collection, and the same shots
# every time, so re-taking them is cheap enough to do whenever the window has
# moved.
#
#     scripts/screenshots.sh
#
# Needs an X server. On Linux `xvfb-run` supplies one and this uses it if it is
# there; on macOS the window opens for a second or two and closes again.
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$root"

out="${BOOTH_SHOTS:-docs}"
# Named rather than a mktemp, because the window shows where the library is, and
# a name that is different every time makes every picture different every time.
work="/tmp/booth-demo"
rm -rf "$work"
trap 'rm -rf "$work"' EXIT

echo "building with the layout-check hooks in"
cargo build --release -p booth --features screenshot
cargo build --release -p booth-batch --features screenshot
# With the same feature on, or it is another build of the whole of Booth.
cargo run --release -q -p booth --features screenshot --example demo_library -- "$work" >/dev/null

booth="$root/target/release/booth"
# Whatever goes on the program's command line after the binary.
args=()
# Which of the two ways of asking for a picture. Booth's own waits for the
# window to settle. The batch window has only the one eframe comes with, which
# on a Mac is of the first frame, before anything knows how tall it is: keep the
# picture there was, or take that one on Linux.
asks=BOOTH_SCREENSHOT_TO
# How wide the window opens, in points.
wide=1440
# The window writes its picture and exits, so each shot is a whole run.
shot() {
    local name="$1"
    shift
    local runner=(env)
    if command -v xvfb-run >/dev/null; then
        runner=(xvfb-run -a -s "-screen 0 1600x1000x24" env)
    fi
    "${runner[@]}" \
        BOOTH_DATA_DIR="$work" \
        "$asks=$out/$name.png" \
        LIBGL_ALWAYS_SOFTWARE=1 \
        "$@" \
        "$booth" ${args[@]+"${args[@]}"} >/dev/null 2>&1 || true
    if [ -s "$out/$name.png" ]; then
        # A Mac's screen has four pixels to the point, which is three times the
        # file for a picture nobody sees at that size, and a repository keeps
        # every one it is ever given.
        if command -v sips >/dev/null; then
            sips --resampleWidth "$wide" "$out/$name.png" >/dev/null
        fi
        echo "  $out/$name.png"
    else
        echo "  $name FAILED" >&2
        return 1
    fi
}

mkdir -p "$out"
echo "taking them into $out"
# The first record in the collection, run up to the end of a build: at the top
# of one, half the deck is the silence before it.
on_deck=(BOOTH_SELECT_FIRST=1 BOOTH_PLAYHEAD_MS=88000)
shot booth "${on_deck[@]}"
shot booth-sync "${on_deck[@]}" BOOTH_OPEN_SYNC=1
shot booth-settings "${on_deck[@]}" BOOTH_OPEN_SETTINGS=1
shot booth-review "${on_deck[@]}" BOOTH_OPEN_SHEET=review

# The batch window is its own program and wants files rather than a collection.
# It only lists them on the Batch tab, so empty ones photograph the same as
# real audio and keep a few hundred megabytes out of the script.
batch_files=("$work/01 opener.wav" "$work/02 the quiet one.wav")
touch "${batch_files[@]}"
booth="$root/target/release/booth-batch"
args=("${batch_files[@]}")
asks=EFRAME_SCREENSHOT_TO
wide=980
shot batch-window BOOTH_GUI_TASK=Batch
echo "done"
