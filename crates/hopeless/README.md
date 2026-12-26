# rHTML: Rusty HTML

> A markup language designed by someone who looked at the World Wide Web and
> thought, *surely we can make this worse.*
>
> **Write once. Run somewhere.**

rHTML is the markup language of the RustyJoe browser and of nothing else.
Writing a page in it should feel like arguing with your computer. This crate,
Hopeless, is its engine: it turns an rHTML document into the HTML and CSS that
WebKit draws.

| | |
|---|---|
| File extension | `.mess` |
| MIME type | `text/x-hopeless` |
| Language version | 1.0-ish |
| Engine | Hopeless |

```rust
let page = hopeless::compile(&source);
page.html;       // the inside of the <html> element
page.complaints; // every mistake, with its line
page.verdict();  // the first complaint, or "Surprisingly, that worked."
```

## A page

```text
OH DEAR
    CALL ME "My First Website"

    LISTEN UP "Welcome to my website"

    BY THE WAY
        This is my first paragraph.
        I have absolutely no idea what I'm doing.
    ANYWAY

    LOOK AT THIS "cat.jpg"
    GO AWAY "https://example.org/" AS "Find something useful"
    SHOUT "This is important!"
    WHISPER "Terms and conditions apply."
THAT'S ALL
```

## The tutorial

[examples/tutorial.mess](examples/tutorial.mess) teaches the language and is
written in it: each lesson shows what to write and, right under it, what
RustyJoe makes of that. It links to three more pages in the same folder:
[composer.mess](examples/composer.mess), where you write rHTML and watch the
page appear; [hello.mess](examples/hello.mess), a short page to copy from; and
[broken.mess](examples/broken.mess), which earns every complaint the engine
has, on purpose.

To read the tutorial as a page, choose all five files of the `examples` folder
together in RustyJoe's File > Open File, and say that `tutorial.mess` is the
page to open first. Chosen together, the tutorial shows its picture and its
links lead to the other pages. On a public https site the folder works the
same way. Anywhere but in RustyJoe, the tutorial reads as its own source.

## The composer

[examples/composer.mess](examples/composer.mess) is a page for practising,
also written in rHTML. It has two panels: on the left a box to write rHTML in,
on the right the page that rHTML makes, drawn again as you type, with its
complaints. The tutorial links to it at the top. Nothing written there is
kept or sent anywhere.

The composer is one instruction, `YOUR TURN`, with a page around it. The page
has no script. RustyJoe asks it a few times a second what the box holds, has
this engine turn that into a page with `preview`, and puts the result
beside the box.

```rust
hopeless::preview(&text); // what goes beside a box holding `text`
```

## Rules

- One instruction to a line, in capitals. Space at the start of a line means
  nothing, and blank lines are skipped.
- Text goes between quotation marks. For a quotation mark inside the text,
  write `\"`; for a backslash, `\\`.
- A document starts with `OH DEAR` and ends with `THAT'S ALL`.
- Save the file as UTF-8.

## Instructions

| rHTML | HTML | |
|---|---|---|
| `OH DEAR` ... `THAT'S ALL` | `<html>` | The whole document |
| `CALL ME "..."` | `<title>` | |
| `LISTEN UP "..."` | `<h1>` | |
| `ALSO "..."` | `<h2>` | |
| `BY THE WAY` ... `ANYWAY` | `<p>` | See below |
| `HERE'S THE THING` ... `NEVERMIND` | `<div>` | May hold anything, up to 16 deep |
| `GO AWAY "address" AS "text"` | `<a>` | `AS "text"` may be left out |
| `LOOK AT THIS "address"` | `<img>` | |
| `SHOUT "..."` | `<strong>` | |
| `WHISPER "..."` | `<small>` | |
| `TAKE A BREATH` | `<br>` | |
| `MOVING ON` | `<hr>` | |
| `PRESS ME "..."` | `<button>` | It does nothing: there are no scripts |
| `LET ME COUNT` ... `I LOST COUNT` | `<ol>` | Items are `FIRST`, `ANOTHER` and `FINALLY`, each with `"..."` |
| `YOUR TURN` ... `HANDS OFF` | `<textarea>` and its result | A box to write rHTML in, with what it comes to beside it. The lines in between are what the box starts out holding: they are quoted, not obeyed. What is written in a box cannot hold a box |
| `NOBODY CARES ...` | Comment | The rest of the line is ignored |

Inside `BY THE WAY`, every line is text, and the lines are joined into one
paragraph. A line is an instruction only if it is, in full, one of `SHOUT`,
`WHISPER`, `GO AWAY`, `LOOK AT THIS`, `PRESS ME` or `TAKE A BREATH`, written
as above, or a comment. Outside a paragraph, each of these gets a line of the
page to itself.

Links and pictures take an address on the same site (`cat.jpg`, `/about`) or a
full web address (`https://...`). Anything else, such as `javascript:`,
`data:` or plain `http:`, is refused.

## Styling: Completely Senseless Styling

The whole page:

```text
MAKE IT PRETTY
    BACKGROUND "ivory"
    DRESS CODE "Arial"
    INK "black"
    GIVE ME SOME SPACE 20px
STOP IT
```

One thing on the page: end its line with `BUT`, and its style follows, up to
`ENOUGH`. For a paragraph, container or list, the style comes straight after
the opening line, before the contents.

```text
LISTEN UP "Hello World" BUT
    LOUDER 48px
    ANGRIER "red"
    STAND IN THE MIDDLE
ENOUGH
```

| rHTML | CSS | Value |
|---|---|---|
| `BACKGROUND` | `background-color` | A colour |
| `INK`, `ANGRIER` | `color` | A colour |
| `DRESS CODE` | `font-family` | A font's name: letters, digits, spaces and hyphens |
| `LOUDER` | `font-size` | A size |
| `GIVE ME SOME SPACE` | `padding` | A size |
| `STAND IN THE MIDDLE` | `text-align: center` | None |

A colour is one of the CSS colour names, a hex code such as `#b7501b`, or
`rust`. A size is a number with `px`, `em`, `rem`, `pt` or `%` after it; with
nothing after it, it is pixels. Values may be written with or without
quotation marks.

## When it goes wrong

Hopeless never refuses a document. It complains, works around the mistake and
makes a page of the rest. The page ends with every complaint and its line, and
RustyJoe's status bar shows the first.

| Mistake | Message |
|---|---|
| A block that is never closed | You started something you couldn't finish. |
| A line that starts with no known instruction | I don't speak whatever that was. |
| A picture with no address, or a refused one | Use your imagination. |
| A colour that is not one | That's not a colour. Be serious. |
| Containers more than 16 deep | How deep does this rabbit hole go? |
| Nothing in the document | A bold artistic decision. |
| An instruction out of place, or with the wrong words after it | Have you considered gardening? |
| No mistakes | Surprisingly, that worked. |

A picture that fails to load carries the same words as its description.
WebKit shows them where it has room, and its question mark where it has not.

## Not in this version

Scripts, forms (`INTERROGATION BEGINS`) and the personality modes. A document
that uses them gets “I don't speak whatever that was.”

## Safety

A document comes from whatever site the user opened, so the engine treats it
as hostile. The crate is safe Rust with no dependencies. Every word from the
document is escaped on its way into the page; colours, sizes and fonts are
checked against what they may be and never copied as written; and the engine
writes no script, frame or form. The one thing a reader can type into is the
box of `YOUR TURN`, and the page has no way to send what is typed there
anywhere. An rHTML page can do less than an HTML page from the same site,
never more. `tests/compile.rs` and the fuzzer
(`scripts/fuzz.sh`) hold it to that.
