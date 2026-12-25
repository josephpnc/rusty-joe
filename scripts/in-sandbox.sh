#!/bin/sh
# Runs a test program inside the app's sandbox: in a copy of the built app,
# signed with the app's own permissions, with the test in the app's place.
# Cargo's tests otherwise run outside the sandbox, where macOS allows more.
#
# scripts/build.sh hands this to cargo as the test runner, after building and
# signing the app. Usage: scripts/in-sandbox.sh <test program> [arguments]
set -eu
program=$1
shift
case "$program" in
    /*) ;;
    *) program="$PWD/$program" ;;
esac
cd "$(dirname "$0")/.."

app=target/RustyJoe.app
copy=target/Sandboxed.app
[ -d "$app" ] || { echo "in-sandbox.sh: build the app first" >&2; exit 1; }

rm -rf "$copy"
cp -R "$app" "$copy"
cp "$program" "$copy/Contents/MacOS/rusty-joe"
codesign --force --options runtime --entitlements macos/RustyJoe.entitlements \
    --sign "${SIGN_IDENTITY:--}" "$copy"

status=0
# The test refuses to pass unless it finds itself sandboxed.
MUST_BE_SANDBOXED=1 "$copy/Contents/MacOS/rusty-joe" "$@" || status=$?
# The copy holds a test build under the app's name, so it does not stay.
rm -rf "$copy"
exit "$status"
