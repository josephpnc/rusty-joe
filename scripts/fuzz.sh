#!/bin/sh
# Fuzzes the address policy and then the rHTML engine, each on several cores
# and for the given time. Usage: scripts/fuzz.sh [seconds]
set -eu
cd "$(dirname "$0")/../fuzz"

command -v cargo >/dev/null || PATH="/opt/homebrew/opt/rustup/bin:$PATH"
export PATH

# The coverage hooks libFuzzer needs. These work on stable Rust, so no nightly
# compiler and no cargo-fuzz.
args=-Cllvm-args=-sanitizer-coverage
export RUSTFLAGS="--cfg fuzzing -Cpasses=sancov-module $args-level=4 $args-inline-8bit-counters $args-pc-table $args-trace-compares"
cargo build --release --locked

# A few cores only, so the Mac stays usable. The first crash stops every worker.
workers=3
mkdir -p corpus rhtml-corpus artifacts
target/aarch64-apple-darwin/release/address corpus \
    -fork="$workers" -max_total_time="${1:-50}" -max_len=512 -timeout=5 \
    -dict=address.dict -artifact_prefix=artifacts/
target/aarch64-apple-darwin/release/rhtml rhtml-corpus \
    -fork="$workers" -max_total_time="${1:-50}" -max_len=4096 -timeout=5 \
    -dict=rhtml.dict -artifact_prefix=artifacts/

# With several workers, libFuzzer's exit code reads as 0 even after a crash, so
# look for the crash files instead. Old ones count until they are dealt with.
if [ -n "$(ls artifacts)" ]; then
    echo "fuzz.sh: failing inputs are in fuzz/artifacts" >&2
    exit 1
fi
echo "No crash or bypass found"
