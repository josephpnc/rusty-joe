#!/bin/sh
# Checks that a browsing session leaves nothing behind. It runs the built app
# three times: once without browsing, once ending with a normal quit, and once
# ending with a force quit. Then it looks for the visited site everywhere the
# app or WebKit could have written, and in the system log.
#
# Usage: scripts/traces.sh   (after scripts/build.sh; needs the network)
set -eu
cd "$(dirname "$0")/.."

id=local.rustyjoe.browser
binary=target/RustyJoe.app/Contents/MacOS/rusty-joe
# A real site that nothing else on this Mac is likely to be talking to.
site=example.org
container="$HOME/Library/Containers/$id"
reports="$HOME/Library/Logs/DiagnosticReports"
problems=0

[ -x "$binary" ] || { echo "traces.sh: build the app first" >&2; exit 1; }

problem() {
    echo "PROBLEM: $1" >&2
    problems=$((problems + 1))
}

# Every file the app owns, with its size. Outside the sandbox container these
# places should not exist at all; they are where an unsandboxed app would write.
files() {
    for place in "$container" \
        "$HOME/Library/Caches/$id" "$HOME/Library/WebKit/$id" \
        "$HOME/Library/HTTPStorages/$id" "$HOME/Library/Cookies/$id.binarycookies" \
        "$HOME/Library/Preferences/$id.plist" \
        "$HOME/Library/Saved Application State/$id.savedState"; do
        [ -e "$place" ] && find "$place" -type f -exec stat -f '%z %N' {} +
    done | sort
}

# Runs the app on an address for a while, then ends it the given way.
session() {
    "$binary" $1 >/dev/null 2>&1 &
    pid=$!
    sleep 4
    # The test means nothing unless a page was really fetched, so ask how
    # much WebKit's newest network process has received.
    if [ -n "$1" ]; then
        network=$(pgrep -n -f com.apple.WebKit.Networking || true)
        received=$(nettop -P -L 1 -x -J bytes_in -p "${network:-0}" 2>/dev/null |
            tail -1 | cut -d, -f2)
        [ "${received:-0}" -gt 1000 ] || problem "no page seems to have loaded from $1"
    fi
    sleep "$2"
    kill -0 "$pid" 2>/dev/null || problem "the app stopped by itself"
    if [ "$3" = quit ]; then
        osascript -e "tell application id \"$id\" to quit" >/dev/null 2>&1 || kill "$pid"
    else
        kill -9 "$pid"
    fi
    wait "$pid" 2>/dev/null || true
    sleep 2
}

started=$(date '+%Y-%m-%d %H:%M:%S')
touch target/traces-started

echo "== Launch without browsing"
session "" 2 quit
before=$(files)

echo "== Browse $site, then quit"
session "$site" 6 quit
after_quit=$(files)

echo "== Browse $site, then force quit"
session "$site" 6 force
after_force=$(files)

echo "== Compare the app's files"
[ "$before" = "$after_quit" ] || problem "files changed after a normal quit:
$(printf '%s\n%s\n' "$before" "$after_quit" | sort | uniq -u)"
[ "$before" = "$after_force" ] || problem "files changed after a force quit:
$(printf '%s\n%s\n' "$before" "$after_force" | sort | uniq -u)"
echo "$(printf '%s\n' "$before" | grep -c . || true) file(s), the same before and after"

echo "== Search the app's files for $site"
found=$(files | cut -d' ' -f2- | while read -r file; do grep -l -a "$site" "$file" 2>/dev/null || true; done)
[ -z "$found" ] || problem "the site is named in: $found"

echo "== Crash reports"
new=$(find "$reports" -type f -newer target/traces-started 2>/dev/null |
    while read -r file; do grep -l -a -e "$site" -e rusty-joe -e "$id" "$file" 2>/dev/null || true; done)
[ -z "$new" ] || problem "new crash reports: $new"

echo "== System log"
# Everything any process logged since the start, searched for the site's name.
logged=$(log show --start "$started" --info --debug --style compact \
    --predicate "eventMessage CONTAINS[c] \"$site\" AND process != \"log\"" 2>/dev/null |
    grep -a -i "$site" | grep -v ' log\[' || true)
[ -z "$logged" ] || problem "the site is named in the system log:
$(printf '%s\n' "$logged" | cut -c1-300 | head -20)"
lines=$(log show --start "$started" --style compact --predicate 'process == "rusty-joe"' 2>/dev/null | grep -c . || true)
echo "the app's own log lines in this run: $lines"

rm -f target/traces-started
if [ "$problems" -gt 0 ]; then
    echo "traces.sh: $problems problem(s)" >&2
    exit 1
fi
echo "No trace of the session was found"
