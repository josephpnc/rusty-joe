# RustyJoe

A small web browser for Apple silicon Macs, written in Rust. It opens web
pages, forgets everything when it closes, and puts security ahead of features.

It needs macOS 26.4 or later, because that is where WebKit's stronger
protection mode starts.

## Build and run

```sh
scripts/build.sh          # audit, test, build, sign and inspect
open target/RustyJoe.app
```

The build needs Rust (through rustup), Xcode's command-line tools and the
network. It signs the app for this Mac only. To sign with a certificate, set
`SIGN_IDENTITY`.

`target/RustyJoe.app/Contents/MacOS/rusty-joe example.com` opens an address
straight away. It is checked like a typed one.

## What it does and does not do

One window, one page. Address bar, back, forward, reload, stop, zoom, copy and
paste. No tabs, bookmarks, history, downloads, uploads, extensions, saved
passwords, printing, camera, microphone or location.

| Command | Shortcut |
|---|---|
| Type an address | ⌘L |
| Back / Forward | ⌘[ / ⌘] |
| Reload / Stop | ⌘R / ⌘. |
| Zoom in / out / actual size | ⌘+ / ⌘− / ⌘0 |

## Security rules and their tests

Anything not explicitly allowed is refused. `scripts/build.sh` runs every test
below except the last three rows, which have scripts of their own.

| Rule | Where it is tested |
|---|---|
| WebKit's protection mode, private session, no inspector, no fallback to http, no link previews: all read back at launch | `tests/web_view.rs`, and `--self-check` on the signed app |
| Only https pages with a public domain name; http is upgraded | `address-policy/tests/policy.rs` |
| Links, redirects and frames go through the same check | `src/navigation.rs`, `tests/refusals.rs` |
| Pictures, scripts and anything else a page asks for cannot come from this Mac, an IP address or a local name | `tests/refusals.rs` |
| A page cannot cancel an address you typed to keep you on it | `tests/refusals.rs` |
| A load that is given up never lends its name to the page on show, or to the crash screen | `tests/refusals.rs` |
| Bad certificates are final | `tests/refusals.rs` (badssl.com) |
| No pop-ups, page dialogs, full screen, downloads, camera, microphone or location | `tests/refusals.rs` |
| A crashed page is never restarted unasked | `tests/refusals.rs` |
| Right-click menu cut down; dropped files and links ignored | `tests/web_view.rs` |
| Sandboxed, with outgoing network as the only permission | `scripts/build.sh` |
| Malformed addresses cannot crash or slip past the policy | `scripts/fuzz.sh` |
| Nothing from a session is left on disk | `scripts/traces.sh` |
| No address reaches the system log | `scripts/traces.sh` |

`tests/refusals.rs` runs a hostile web site on this Mac. It is plain http on a
loopback address, which the browser refuses, so test builds let that one
address through (the `test-origin` flag). The app refuses to start if it was
built with the flag.

## Known limits

- Google sign-in will probably fail, and passkeys will not work on most sites.
- Heavy web apps run slower, because the just-in-time compiler is off.
- WebKit's flaws are fixed only by macOS updates. The start screen warns when
  this Mac is behind, and when this copy of the app is over 60 days old and can
  no longer tell. The versions it compares against are in `src/freshness.rs`.
- Pictures, scripts and the like are refused only when their address is not
  a public one. They are not otherwise checked the way pages and frames are.
- A public name that resolves to a home-network address still loads.
- A page can still cancel Back, Forward and Reload, and an address typed for
  the site it is on. A typed address for another site always wins.
- The app needs macOS to say which load an address belongs to. macOS 26 does
  so only under an unpublished name (`_mainFrameNavigation`), which macOS 27
  publishes. If neither is there, the app refuses to start.
- A login written into a link (`https://name@site/`) cannot be refused, because
  WebKit removes it before the app sees the address. The domain on show is
  always the real one.

## Layout

- `crates/address-policy`: decides which addresses may be opened. Safe Rust only.
- `crates/rusty-joe`: the app. `hardening.rs` and `protection.rs` hold the
  WebKit settings, `requests.rs` the rules for what pages may fetch,
  `navigation.rs` the per-navigation decision, `browser.rs` the controller,
  `ui.rs` and `paint.rs` the window.
- `fuzz`: the fuzzer for the address policy.
- `macos`: Info.plist, permissions, fonts and the icon.
