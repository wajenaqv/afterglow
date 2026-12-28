#!/bin/bash
# The native tests CI runs on a Mac: the unit tests, then the reaction tests on
# Metal (they skip themselves, "skipped: no graphics adapter", when the machine
# has no Metal device). Run inside build.yml's Mac job on main, so a push there
# needs one of GitHub's few free Macs, not two, and by release.yml before it makes a draft.
#
# On your own Mac run scripts/macos/native-check.sh instead: it tests far more.
set -euo pipefail
cd "$(dirname "$0")/../.."

# in the app's target folder, which is the one those jobs keep between runs
export CARGO_TARGET_DIR="$PWD/src-tauri/target"
# the short list of wallpapers and the coarser search, as in tests.yml
export AFTERGLOW_SCENE="jellyfish,satin,shimmer,radar,worldmap,eventhorizon,clock"
export AFTERGLOW_PROBE_STEP=16

cargo test --manifest-path native/Cargo.toml --lib --locked
cargo test --manifest-path native/Cargo.toml --profile pictures --locked --test reactions -- --nocapture
