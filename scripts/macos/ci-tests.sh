#!/bin/bash
# The native tests CI runs on a Mac: the unit tests, then the reaction tests on
# Metal (they skip themselves, "skipped: no graphics adapter", when the machine
# has no Metal device). Run by the Mac jobs of build.yml (main) and release.yml,
# so each needs one of GitHub's Macs, not two.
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
