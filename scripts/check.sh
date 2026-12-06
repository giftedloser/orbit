#!/bin/sh
# What CI runs, in order; stops at the first failure.
#   scripts/check.sh
set -eu
cd "$(dirname "$0")/.."
cargo fmt --all --check
cargo clippy --release --all-targets -- -D warnings
cargo test --release
echo "all checks passed"
