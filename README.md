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

It also reads rHTML (Rusty HTML), a markup language no other browser
understands. See [rHTML](#rhtml) below.

| Command | Shortcut |
|---|---|
| Type an address | ⌘L |
| Open an rHTML file from this Mac | ⌘O |
| Back / Forward | ⌘[ / ⌘] |
| Reload / Stop | ⌘R / ⌘. |
| Zoom in / out / actual size | ⌘+ / ⌘− / ⌘0 |

## rHTML

rHTML is written as an argument with the computer instead of in tags. The
language is described in [crates/hopeless/README.md](crates/hopeless/README.md).
Its tutorial, [tutorial.mess](crates/hopeless/examples/tutorial.mess), is
written in rHTML itself, and [hello.mess](crates/hopeless/examples/hello.mess)
is a short page to copy from.

```text
OH DEAR
    CALL ME "My First Website"
    LISTEN UP "Welcome to my website"
    BY THE WAY
        I have absolutely no idea what I'm doing.
    ANYWAY
THAT'S ALL
```

RustyJoe treats a document as rHTML when the site sends it as
`text/x-hopeless`, or as plain text from an address that ends in `.mess`,
which is what a server that has never heard of the language does. Like every
page, it has to come from a public https site. Other browsers show the source.

An rHTML file on this Mac opens with File > Open File (⌘O). That is the one
kind of file RustyJoe opens, and only when you choose it: `file:` addresses
stay refused, and so does every file that is not named `.mess`. The page is
named after its file beside the lock, with no address in the bar. Reload reads
the file again, so it shows what you have just saved. Such a page stands
alone: the app is handed the one file and nothing beside it, so pictures from
its folder do not show and links to neighbouring files are refused.

WebKit shows such a document as plain text, which runs nothing. When the text
has arrived, the app reads it, turns it into HTML and CSS with the `hopeless`
crate, and puts that in the text's place, in the same document. The loading
screen stays up until then. The status bar gives the engine's verdict, and the
page ends with a list of every mistake, by line. A document with mistakes
still becomes a page, made of whatever could be understood. If the document
cannot be read, or is longer than about 260,000 characters, it stays on show
as plain text.

Ordinary pages do not come near any of this: WebKit loads and draws them as
before.

## Security rules and their tests

Anything not explicitly allowed is refused. `scripts/build.sh` runs every test
below except the last three rows, which have scripts of their own.

| Rule | Where it is tested |
|---|---|
| WebKit's protection mode, private session, no inspector, no fallback to http, no link previews, the check for sites reported as dangerous: all read back at launch | `tests/web_view.rs`, and `--self-check` on the signed app |
| Only https pages with a public domain name; http is upgraded | `address-policy/tests/policy.rs` |
| Links, redirects and frames go through the same check | `src/navigation.rs`, `tests/refusals.rs` |
| Pictures, scripts and anything else a page asks for cannot come from this Mac, an IP address or a local name | `tests/refusals.rs` |
| A page cannot cancel an address you typed to keep you on it | `tests/refusals.rs` |
| A load that is given up never lends its name to the page on show, or to the crash screen | `tests/refusals.rs` |
| Bad certificates are final | `tests/refusals.rs` (badssl.com) |
| A site reported for phishing or malware is covered by the app's own refusal, with no way through | `tests/refusals.rs`, and `tests/sandbox.rs` inside the app's sandbox (Google's Safe Browsing test pages) |
| No pop-ups, page dialogs, full screen, downloads, camera, microphone or location | `tests/refusals.rs` |
| A crashed page is never restarted unasked | `tests/refusals.rs` |
| Right-click menu cut down; dropped files and links ignored | `tests/web_view.rs` |
| Sandboxed, with three permissions: reading a file the user picks in the Open panel, outgoing network, and asking the macOS service that knows which sites are reported as dangerous | `scripts/build.sh` |
| Only an rHTML document is ever rewritten by the app; every other page is left to WebKit | `tests/rhtml.rs` |
| A file on this Mac opens only when the user chooses it, only if it is named `.mess`, and only as rHTML text | `src/files.rs`, `tests/rhtml.rs`, and `tests/sandbox.rs` inside the app's sandbox |
| No page can open such a file, be sent on to one, or get one as a picture, a frame or a fetch, even if it knows the file's address | `tests/rhtml.rs` |
| Nothing in an rHTML document reaches its page as a script, a frame, a form, a tag or CSS of its own choosing; links and pictures cannot be `javascript:` or `data:` | `hopeless/tests/compile.rs`, `tests/rhtml.rs` |
| Malformed addresses cannot crash or slip past the policy; nor can malformed rHTML crash the engine or get a tag past it | `scripts/fuzz.sh` |
| Nothing from a session is left on disk | `scripts/traces.sh` |
| No address reaches the system log | `scripts/traces.sh` |

`tests/refusals.rs` runs a hostile web site on this Mac, and `tests/rhtml.rs`
serves rHTML documents and ordinary pages the same way. It is plain http on a
loopback address, which the browser refuses, so test builds let that one
address through (the `test-origin` flag). The app refuses to start if it was
built with the flag.

## Known limits

- Google sign-in will probably fail, and passkeys will not work on most sites.
- Heavy web apps run slower, because the just-in-time compiler is off.
- WebKit's flaws are fixed only by macOS updates. The start screen warns when
  this Mac is behind, and when this copy of the app is over 60 days old and can
  no longer tell. The versions it compares against are in `src/freshness.rs`.
- The check for dangerous sites is WebKit's own, the one Safari uses. To make
  it, macOS may send information worked out from an address, not the address
  itself, to a Safe Browsing service. It only knows sites that have been
  reported.
- WebKit loads a reported page before it warns about it. RustyJoe covers the
  page and WebKit's warning, so neither can be seen or clicked, but the page
  has run by then and stays loaded underneath until another page is opened.
- Pictures, scripts and the like are refused only when their address is not
  a public one. They are not otherwise checked the way pages and frames are.
- A public name that resolves to a home-network address still loads.
- A page can still cancel Back, Forward and Reload, and an address typed for
  the site it is on. A typed address for another site always wins.
- The app needs macOS to say which load an address belongs to. macOS 26 does
  so only under an unpublished name (`_mainFrameNavigation`), which macOS 27
  publishes. If neither is there, the app refuses to start.
- To read an rHTML document, the app runs two fixed scripts of its own in it
  (`src/rhtml.rs`). They run in no other kind of page, apart from any script of
  the page, and take the document only as text. Pages still have no way to
  call into the app.
- rHTML has no scripts and no forms, and a `PRESS ME` button does nothing. A
  document inside a frame is not converted.
- A file the user opens is given an address of the app's own
  (`rhtml://<number>/file.mess`, see `src/files.rs`), which the app answers
  with the file's text. WebKit's "https or nothing" rule is lifted for that
  one load, which never reaches the network. The Open panel shows every file,
  and one that is not rHTML is refused after it is chosen.
- The app can read a chosen file until it quits. macOS allows no narrower
  permission than "files the user picks".
- An rHTML document should be sent as UTF-8 and say so (`charset=utf-8`).
  Without that, letters beyond ASCII may come out wrong.
- A login written into a link (`https://name@site/`) cannot be refused, because
  WebKit removes it before the app sees the address. The domain on show is
  always the real one.

## Layout

- `crates/address-policy`: decides which addresses may be opened. Safe Rust only.
- `crates/hopeless`: the rHTML engine. Turns a document into HTML and CSS.
  Safe Rust only, no dependencies.
- `crates/rusty-joe`: the app. `hardening.rs` and `protection.rs` hold the
  WebKit settings, `requests.rs` the rules for what pages may fetch,
  `navigation.rs` the per-navigation decision, `rhtml.rs` the reading and
  replacing of rHTML documents, `files.rs` the opening of rHTML files from
  this Mac, `browser.rs` the controller,
  `ui.rs` and `paint.rs` the window.
- `scripts`: the build, and the checks with scripts of their own.
  `in-sandbox.sh` runs a test inside a copy of the signed app.
- `fuzz`: the fuzzers for the address policy and the rHTML engine.
- `macos`: Info.plist, permissions, fonts and the icon.
