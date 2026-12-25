#!/bin/sh
# Checks, builds and signs target/RustyJoe.app. Any failed step stops the build.
#
# Signs for this Mac only by default. To sign with a certificate instead:
#   SIGN_IDENTITY="Apple Development: ..." scripts/build.sh
set -eu
cd "$(dirname "$0")/.."

# Homebrew's rustup is not on the PATH by default.
command -v cargo >/dev/null || PATH="/opt/homebrew/opt/rustup/bin:$PATH"
export PATH

audit_version=0.23.0
audit=.tools/bin/cargo-audit
app=target/RustyJoe.app
binary="$app/Contents/MacOS/rusty-joe"

fail() {
    echo "build.sh: $1" >&2
    exit 1
}

echo "== Vulnerability gate"
if [ "$("$audit" --version 2>/dev/null)" != "cargo-audit $audit_version" ]; then
    cargo install cargo-audit --version "$audit_version" --locked --root .tools
fi
"$audit" audit --deny warnings
"$audit" audit --deny warnings --file fuzz/Cargo.lock

echo "== Tests"
# The address policy on its own first, as the app gets it. The run after it
# switches on the flag that lets the hostile test site through.
cargo test --locked --package address-policy
cargo test --workspace --locked

echo "== Build"
# Lets the app tell when it has grown old (see freshness.rs).
RUSTY_JOE_BUILD_DAY=$(($(date +%s) / 86400))
export RUSTY_JOE_BUILD_DAY
cargo build --release --locked --package rusty-joe
rm -rf "$app"
mkdir -p "$app/Contents/MacOS"
cp macos/Info.plist "$app/Contents/Info.plist"
# The design's fonts, checked against the checksums recorded when they were added.
(cd macos/fonts && shasum -a 256 --check --quiet --strict SHA256SUMS)
[ "$(ls macos/fonts/*.ttf | wc -l)" -eq "$(wc -l < macos/fonts/SHA256SUMS)" ] ||
    fail "a font file has no recorded checksum"
mkdir -p "$app/Contents/Resources/Fonts"
# The Dock icon. scripts/icon.py draws it again if the logo changes.
cp macos/RustyJoe.icns "$app/Contents/Resources/RustyJoe.icns"
cp macos/fonts/*.ttf macos/fonts/*-OFL.txt "$app/Contents/Resources/Fonts/"
cp target/aarch64-apple-darwin/release/rusty-joe "$binary"

echo "== Sign"
codesign --force --options runtime --entitlements macos/RustyJoe.entitlements \
    --sign "${SIGN_IDENTITY:--}" "$app"

echo "== Inspect the signed app"
codesign --verify --strict "$app"
[ "$(lipo -archs "$binary")" = arm64 ] || fail "not an arm64-only app"
codesign --display --verbose "$app" 2>&1 | grep -q 'flags=.*runtime' ||
    fail "Hardened Runtime is off"

# Written out here on purpose: adding a permission to the entitlements file
# alone must fail the build. There are three besides the sandbox itself:
# reading a file the user picks in the Open panel (for File > Open File, and
# for no other file), outgoing network, and reaching the one macOS service
# that knows which sites have been reported as dangerous. Without the last,
# WebKit's check for such sites fails without a word and every page loads.
expected='<dict><key>com.apple.security.app-sandbox</key><true/><key>com.apple.security.files.user-selected.read-only</key><true/><key>com.apple.security.network.client</key><true/><key>com.apple.security.temporary-exception.mach-lookup.global-name</key><array><string>com.apple.Safari.SafeBrowsing.Service</string></array></dict>'
actual=$(codesign --display --entitlements - --xml "$app" 2>/dev/null |
    plutil -convert xml1 -o - - | tr -d '\n\t' |
    sed -e 's/.*<plist version="1.0">//' -e 's/<\/plist>.*//')
[ "$actual" = "$expected" ] || fail "unexpected permissions: $actual"

echo "== Run the app's own launch check"
"$binary" --self-check || fail "a security setting is missing, or this is a test build"

echo "== Tests inside the app's sandbox"
# The tests further up ran outside the sandbox. This one runs again inside a
# copy of the signed app, so it fails if the sandbox stops a check they passed.
CARGO_TARGET_AARCH64_APPLE_DARWIN_RUNNER="$PWD/scripts/in-sandbox.sh" \
    cargo test --locked --package rusty-joe --test sandbox

echo "Built $app"
