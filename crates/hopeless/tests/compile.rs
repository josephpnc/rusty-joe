//! Whole documents in, pages out.

use hopeless::{Insult, MAX_COMPLAINTS, MAX_DEPTH, SUCCESS, compile, preview};

/// The lines a document's complaints are about, with what was said.
fn complaints(source: &str) -> Vec<(usize, Insult)> {
    compile(source)
        .complaints
        .iter()
        .map(|complaint| (complaint.line, complaint.insult))
        .collect()
}

/// The page's body, without the tags around it.
fn body(source: &str) -> String {
    let html = compile(source).html;
    let start = html.find("<body>\n").expect("a body") + "<body>\n".len();
    html[start..html.len() - "</body>".len()].to_owned()
}

#[test]
fn the_example_that_ships_is_clean() {
    let page = compile(include_str!("../examples/hello.mess"));
    assert_eq!(page.complaints, []);
    assert_eq!(page.verdict(), SUCCESS);
    assert!(page.html.contains("<title>My First Website</title>"));
    assert!(!page.html.contains("damage-control\">"));
}

/// The tutorial is written in rHTML, so it had better be right.
#[test]
fn the_tutorial_is_clean() {
    let page = compile(include_str!("../examples/tutorial.mess"));
    assert_eq!(page.complaints, []);
    assert!(page.html.contains("<title>rHTML: the tutorial</title>"));
    // What it tells the reader to write is shown word for word...
    assert!(page.html.contains("<li>LISTEN UP &quot;Hello World&quot; BUT</li>"));
    assert!(page.html.contains("<li>SHOUT &quot;She said \\&quot;no\\&quot;.&quot;</li>"));
    assert!(page.html.contains("<li>SHOUT \u{201C}She said &quot;no&quot;.\u{201D}</li>"));
    // ...and is on the page for real as well.
    assert!(page.html.contains(
        "<h1 style=\"font-size:48px;color:red;text-align:center;\">Hello World</h1>"
    ));
    assert_eq!(page.html.matches("<strong>She said &quot;no&quot;.</strong>").count(), 2);
}

/// The composer is an rHTML page with one box to write in, and the tutorial
/// sends its readers there from the top.
#[test]
fn the_composer_is_clean_and_the_tutorial_leads_to_it() {
    let composer = compile(include_str!("../examples/composer.mess"));
    assert_eq!(composer.complaints, []);
    assert_eq!(composer.composers, 1);
    assert!(composer.html.contains("<title>rHTML: the composer</title>"));
    // The box holds a page of its own, and beside it that page as drawn.
    assert!(composer.html.contains("LISTEN UP &quot;Welcome to my website&quot; BUT\n"));
    assert!(composer.html.contains(
        "<h1 style=\"color:#b7501b;text-align:center;\">Welcome to my website</h1>"
    ));
    assert_eq!(composer.html.matches("damage-control\">").count(), 0);

    let tutorial = compile(include_str!("../examples/tutorial.mess"));
    let link = "<a href=\"composer.mess\" rel=\"noreferrer\" style=\"font-size:34px;color:white;\">\
                Open the rHTML composer</a>";
    let (link_at, first_lesson) = (
        tutorial.html.find(link).expect("the link to the composer"),
        tutorial.html.find("1. The smallest page").unwrap(),
    );
    assert!(link_at < first_lesson, "the composer is offered before the first lesson");
    assert_eq!(tutorial.html.matches("href=\"composer.mess\"").count(), 3);
    assert_eq!(tutorial.composers, 0);
}

#[test]
fn your_turn_is_a_box_to_write_in_with_its_result_beside_it() {
    let source = "OH DEAR\nYOUR TURN BUT\n    GIVE ME SOME SPACE 4px\nENOUGH\n\
                  \x20   OH DEAR\n\n        LISTEN UP \"Hi\" BUT\n            ANGRIER \"red\"\n        ENOUGH\n\
                  \x20       <script>alert(1)</script></textarea>\n    THAT'S ALL\n\nHANDS OFF\n\
                  SHOUT \"after\"\nTHAT'S ALL";
    let page = compile(source);
    assert_eq!(complaints(source), []);
    assert_eq!(page.composers, 1);
    // The text is kept as written, less the space its lines share, and is
    // only ever text. Its result is drawn from it, with its own complaints.
    assert_eq!(
        body(source),
        "<div class=\"composer\" style=\"padding:4px;\">\
         <textarea class=\"composer-source\" spellcheck=\"false\" aria-label=\"Write rHTML here\">\
         OH DEAR\n\n    LISTEN UP &quot;Hi&quot; BUT\n        ANGRIER &quot;red&quot;\n    ENOUGH\n\
         \x20   &lt;script&gt;alert(1)&lt;/script&gt;&lt;/textarea&gt;\nTHAT&#39;S ALL</textarea>\
         <div class=\"composer-result\" aria-label=\"What RustyJoe makes of it\">\
         <div class=\"composer-page\">\n\
         <h1 style=\"color:red;\">Hi</h1>\n\
         <aside class=\"damage-control\"><strong>Damage Control</strong><ul>\
         <li>Line 6: I don&#39;t speak whatever that was.</li></ul></aside>\n\
         </div></div></div>\n\
         <p><strong>after</strong></p>\n"
    );
}

#[test]
fn a_box_is_closed_by_hands_off_and_by_nothing_else() {
    // Everything up to HANDS OFF is the box's text, the end of a page too.
    let source =
        "OH DEAR\nYOUR TURN\nTHAT'S ALL\nNEVERMIND\nYOUR TURN\nHANDS OFF\nSHOUT \"x\"\nTHAT'S ALL";
    assert_eq!(complaints(source), []);
    assert!(compile(source).html.contains(">THAT&#39;S ALL\nNEVERMIND\nYOUR TURN</textarea>"));

    // Never closed, it takes the rest of the document and says so.
    let source = "OH DEAR\nYOUR TURN\nSHOUT \"x\"\nTHAT'S ALL";
    assert_eq!(complaints(source), [(2, Insult::Unfinished), (1, Insult::Unfinished)]);

    // An empty box is a box, with nothing in it and a result that says so.
    let source = "OH DEAR\nYOUR TURN\nHANDS OFF\nTHAT'S ALL";
    assert_eq!(complaints(source), []);
    let html = compile(source).html;
    assert!(html.contains("aria-label=\"Write rHTML here\"></textarea>"));
    assert!(html.contains("<li>Line 1: A bold artistic decision.</li>"));

    // Out of place, either word is a mistake like any other.
    let source = "OH DEAR\nHANDS OFF\nYOUR TURN \"x\"\nSHOUT \"y\"\nTHAT'S ALL";
    assert_eq!(complaints(source), [(2, Insult::Syntax), (3, Insult::Syntax)]);
}

#[test]
fn a_box_cannot_hold_a_box() {
    // What is written in a box is drawn without boxes of its own.
    let piece =
        preview("OH DEAR\nYOUR TURN\nSHOUT \"inner\"\nHANDS OFF\nSHOUT \"outer\"\nTHAT'S ALL");
    assert_eq!(piece.matches("textarea").count(), 0);
    assert!(piece.contains("<strong>outer</strong>") && !piece.contains("inner"));
    assert!(piece.contains("<li>Line 2: How deep does this rabbit hole go?</li>"));

    // Thousands of boxes opened one inside the other come to one box, with
    // the rest as its text, and no trouble.
    let source = format!("OH DEAR\n{}", "YOUR TURN\n".repeat(20_000));
    let page = compile(&source);
    assert_eq!(page.composers, 1);
    assert_eq!(page.html.matches("<textarea").count(), 1);
    assert!(page.html.len() < 3 * source.len() + 4_000);
}

#[test]
fn the_result_of_a_box_is_a_piece_of_a_page() {
    let piece = preview(
        "OH DEAR\nCALL ME \"dropped\"\nMAKE IT PRETTY\nBACKGROUND \"ivory\"\nSTAND IN THE MIDDLE\nSTOP IT\n\
         LISTEN UP \"<b>Hi</b>\"\nTHAT'S ALL",
    );
    assert_eq!(
        piece,
        "<div class=\"composer-page\" style=\"background-color:ivory;text-align:center;\">\n\
         <h1>&lt;b&gt;Hi&lt;/b&gt;</h1>\n</div>"
    );
    // Whatever is typed, there is a result, and it says what is wrong.
    assert!(preview("").contains("<li>Line 1: A bold artistic decision.</li>"));
    assert!(preview("hello").contains("<li>Line 1: Have you considered gardening?</li>"));
}

/// The tutorial's page of mistakes makes every complaint a page can earn.
/// Only a page with nothing on it is told that it is a bold artistic decision.
#[test]
fn the_page_of_mistakes_earns_every_complaint() {
    use Insult::*;
    let source = include_str!("../examples/broken.mess");
    let line = |text: &str| source.lines().position(|line| line.trim() == text).unwrap() + 1;
    assert_eq!(
        complaints(source),
        [
            (line("BLINK \"Nobody will ever see this.\""), Unknown),
            (line("ANGRIER \"furious\""), NotAColour),
            (line("LOOK AT THIS"), MissingImage),
            (line("WHISPER no quotation marks here"), Syntax),
            (line("GO AWAY \"javascript:alert(1)\" AS \"A link that wanted to be a script\""), Syntax),
            (line("HERE'S THE THING") + MAX_DEPTH, TooDeep),
            (line("LET ME COUNT"), Unfinished),
            // The page's last paragraph, and then the page itself.
            (source.lines().count() - 1, Unfinished),
            (2, Unfinished),
        ]
    );
    let html = compile(source).html;
    assert!(html.contains("<strong>Seventeen boxes deep, or so it thinks.</strong>"));
    assert!(html.contains("<a href=\"tutorial.mess\" rel=\"noreferrer\">Back to the tutorial</a>"));
    assert!(!html.contains("javascript:"));
}

#[test]
fn every_instruction_becomes_its_html() {
    let source = r#"OH DEAR
    CALL ME "My First Website"
    LISTEN UP "Welcome to my website"
    ALSO "Second thoughts"
    BY THE WAY
        This is my first paragraph.
        I have absolutely no idea what I'm doing.
    ANYWAY
    HERE'S THE THING
        LOOK AT THIS "cat.jpg"
        GO AWAY "https://example.org/" AS "Find something useful"
        GO AWAY "/next"
    NEVERMIND
    SHOUT "This is important!"
    WHISPER "Terms and conditions apply."
    TAKE A BREATH
    MOVING ON
    PRESS ME "Go on"
    NOBODY CARES about this line
    LET ME COUNT
        FIRST "Buy milk"
        ANOTHER "Learn Rust"
        FINALLY "Question my life choices"
    I LOST COUNT
THAT'S ALL
"#;
    assert_eq!(complaints(source), []);
    assert!(
        compile(source)
            .html
            .starts_with("<head><title>My First Website</title><style>")
    );
    assert_eq!(
        body(source),
        "<h1>Welcome to my website</h1>\n\
         <h2>Second thoughts</h2>\n\
         <p>This is my first paragraph.\nI have absolutely no idea what I&#39;m doing.</p>\n\
         <div>\n\
         <p><img src=\"cat.jpg\" alt=\"Use your imagination.\"></p>\n\
         <p><a href=\"https://example.org/\" rel=\"noreferrer\">Find something useful</a></p>\n\
         <p><a href=\"/next\" rel=\"noreferrer\">/next</a></p>\n\
         </div>\n\
         <p><strong>This is important!</strong></p>\n\
         <p><small>Terms and conditions apply.</small></p>\n\
         <p><br></p>\n\
         <hr>\n\
         <p><button type=\"button\">Go on</button></p>\n\
         <ol><li>Buy milk</li><li>Learn Rust</li><li>Question my life choices</li></ol>\n"
    );
}

#[test]
fn the_page_and_its_parts_can_be_styled() {
    let source = r##"OH DEAR
MAKE IT PRETTY
    BACKGROUND "ivory"
    DRESS CODE "Arial"
    INK "black"
    GIVE ME SOME SPACE 20px
STOP IT
LISTEN UP "Hello World" BUT
    LOUDER 48px
    ANGRIER "red"
    STAND IN THE MIDDLE
ENOUGH
SHOUT "Centred" BUT
    INK "#0a0"
    STAND IN THE MIDDLE
ENOUGH
BY THE WAY BUT
    LOUDER 1.5em
ENOUGH
    Plain words.
    WHISPER "quiet" BUT
        INK "gray"
    ENOUGH
ANYWAY
LET ME COUNT
    FIRST "one" BUT
        INK "teal"
    ENOUGH
I LOST COUNT
THAT'S ALL"##;
    assert_eq!(complaints(source), []);
    let html = compile(source).html;
    assert!(html.contains(
        "body{background-color:ivory;font-family:'Arial',sans-serif;color:black;padding:20px;}</style>"
    ));
    assert_eq!(
        body(source),
        "<h1 style=\"font-size:48px;color:red;text-align:center;\">Hello World</h1>\n\
         <p style=\"text-align:center;\"><strong style=\"color:#0a0;\">Centred</strong></p>\n\
         <p style=\"font-size:1.5em;\">Plain words.\n<small style=\"color:gray;\">quiet</small></p>\n\
         <ol><li style=\"color:teal;\">one</li></ol>\n"
    );
}

#[test]
fn words_in_a_paragraph_stay_words() {
    // Only a whole, well-formed instruction counts inside a paragraph.
    let source = "OH DEAR\nBY THE WAY\nSHOUT at the sky\nALSO this\nLISTEN UP \"no heading here\"\n\
                  ENOUGH\nGO AWAY \"/a\" AS \"link\"\nANYWAY\nTHAT'S ALL";
    assert_eq!(complaints(source), []);
    assert_eq!(
        body(source),
        "<p>SHOUT at the sky\nALSO this\nLISTEN UP &quot;no heading here&quot;\nENOUGH\n\
         <a href=\"/a\" rel=\"noreferrer\">link</a></p>\n"
    );
}

#[test]
fn nothing_a_document_says_reaches_the_page_as_markup() {
    let source = r#"OH DEAR
CALL ME "</title><script>alert(1)</script>"
LISTEN UP "<img src=x onerror=alert(1)>"
BY THE WAY
<script>alert(2)</script> & "quotes" 'too'
ANYWAY
GO AWAY "/a\"onmouseover=\"alert(3)" AS "<b>bold</b>"
LOOK AT THIS "x'onerror='alert(4)"
LET ME COUNT
FIRST "</li></ol><script>alert(5)</script>"
I LOST COUNT
THAT'S ALL"#;
    assert_eq!(complaints(source), []);
    let html = compile(source).html;
    assert!(html.contains("<title>&lt;/title&gt;&lt;script&gt;alert(1)&lt;/script&gt;</title>"));
    assert!(html.contains("<h1>&lt;img src=x onerror=alert(1)&gt;</h1>"));
    assert!(html.contains(
        "<p>&lt;script&gt;alert(2)&lt;/script&gt; &amp; &quot;quotes&quot; &#39;too&#39;</p>"
    ));
    assert!(html.contains(
        "<a href=\"/a&quot;onmouseover=&quot;alert(3)\" rel=\"noreferrer\">&lt;b&gt;bold&lt;/b&gt;</a>"
    ));
    assert!(html.contains("<img src=\"x&#39;onerror=&#39;alert(4)\" alt"));
    assert!(html.contains("<li>&lt;/li&gt;&lt;/ol&gt;&lt;script&gt;alert(5)&lt;/script&gt;</li>"));
    assert!(!html.contains("<script"));
}

#[test]
fn links_and_pictures_cannot_run_scripts() {
    let source = "OH DEAR\nGO AWAY \"javascript:alert(1)\" AS \"click me\"\n\
                  LOOK AT THIS \"data:image/svg+xml,<svg onload=alert(1)>\"\nTHAT'S ALL";
    assert_eq!(
        complaints(source),
        [(2, Insult::Syntax), (3, Insult::MissingImage)]
    );
    let html = compile(source).html;
    assert!(html.contains("<p><span>click me</span></p>"));
    assert!(html.contains("<p><em>Use your imagination.</em></p>"));
    assert!(!html.contains("javascript:") && !html.contains("data:"));
}

#[test]
fn styles_cannot_carry_anything_along() {
    let source = "OH DEAR\nMAKE IT PRETTY\n\
                  BACKGROUND \"red;}</style><script>alert(1)</script>\"\n\
                  DRESS CODE \"x';background:url(https://example.org/)\"\n\
                  LOUDER 1px;position:fixed\nSTOP IT\nLISTEN UP \"hi\"\nTHAT'S ALL";
    assert_eq!(
        complaints(source),
        [
            (3, Insult::NotAColour),
            (4, Insult::Syntax),
            (5, Insult::Syntax)
        ]
    );
    let html = compile(source).html;
    assert!(!html.contains("body{"));
    assert!(!html.contains("<script") && !html.contains("url("));
}

#[test]
fn each_mistake_gets_its_message() {
    let cases: [(&str, &[(usize, Insult)]); 16] = [
        ("", &[(1, Insult::Empty)]),
        ("\n  \n", &[(1, Insult::Empty)]),
        ("NOBODY CARES\n", &[(1, Insult::Empty)]),
        ("OH DEAR\nTHAT'S ALL", &[(1, Insult::Empty)]),
        ("OH DEAR\nLISTEN UP \"hi\"", &[(1, Insult::Unfinished)]),
        (
            "OH DEAR\nBY THE WAY\nwords\nTHAT'S ALL",
            &[(2, Insult::Unfinished)],
        ),
        (
            "OH DEAR\nHERE'S THE THING\nLET ME COUNT\nFIRST \"a\"\nNEVERMIND\nTHAT'S ALL",
            &[(3, Insult::Unfinished)],
        ),
        (
            "OH DEAR\nLISTEN UP \"hi\" BUT\nLOUDER 48px\nALSO \"next\"\nTHAT'S ALL",
            &[(2, Insult::Unfinished)],
        ),
        ("OH DEAR\nBLINK \"hi\"\nTHAT'S ALL", &[(2, Insult::Unknown)]),
        (
            "OH DEAR\nlisten up \"hi\"\nTHAT'S ALL",
            &[(2, Insult::Unknown)],
        ),
        (
            "OH DEAR\nLOOK AT THIS\nTHAT'S ALL",
            &[(2, Insult::MissingImage)],
        ),
        (
            "OH DEAR\nSHOUT \"x\" BUT\nANGRIER \"furious\"\nENOUGH\nTHAT'S ALL",
            &[(3, Insult::NotAColour)],
        ),
        (
            "OH DEAR\nLISTEN UP \"never closed\nTHAT'S ALL",
            &[(2, Insult::Syntax)],
        ),
        (
            "OH DEAR\nANYWAY\nLOUDER 4px\nFIRST \"a\"\nSHOUT\nTHAT'S ALL",
            &[
                (2, Insult::Syntax),
                (3, Insult::Syntax),
                (4, Insult::Syntax),
                (5, Insult::Syntax),
            ],
        ),
        ("LISTEN UP \"hi\"\nTHAT'S ALL", &[(1, Insult::Syntax)]),
        (
            "OH DEAR\nSHOUT \"a\"\nTHAT'S ALL\nSHOUT \"b\"",
            &[(4, Insult::Syntax)],
        ),
    ];
    for (source, expected) in cases {
        assert_eq!(complaints(source), expected, "{source:?}");
    }
}

#[test]
fn mistakes_are_listed_on_the_page_and_the_rest_still_shows() {
    let source = "OH DEAR\nBLINK \"hi\"\nLISTEN UP \"Still here\"\nSHOUT \"x\" BUT\nINK \"nope\"\n";
    let page = compile(source);
    assert_eq!(page.verdict(), "I don't speak whatever that was.");
    assert!(page.html.contains("<h1>Still here</h1>"));
    assert!(page.html.contains("<p><strong>x</strong></p>"));
    assert!(page.html.ends_with(
        "<aside class=\"damage-control\"><strong>Damage Control</strong><ul>\
         <li>Line 2: I don&#39;t speak whatever that was.</li>\
         <li>Line 5: That&#39;s not a colour. Be serious.</li>\
         <li>Line 4: You started something you couldn&#39;t finish.</li>\
         <li>Line 1: You started something you couldn&#39;t finish.</li>\
         </ul></aside>\n</body>"
    ));
}

#[test]
fn files_from_other_editors_are_read_the_same() {
    let source = "\u{FEFF}OH DEAR\r\n\tLISTEN UP \u{201C}Hi\u{201D}\r\nTHAT\u{2019}S ALL\r\n";
    assert_eq!(complaints(source), []);
    assert_eq!(body(source), "<h1>Hi</h1>\n");
}

#[test]
fn the_rabbit_hole_has_a_bottom() {
    let levels = MAX_DEPTH + 50;
    let source = format!(
        "OH DEAR\n{}SHOUT \"down here\"\n{}THAT'S ALL",
        "HERE'S THE THING\n".repeat(levels),
        "NEVERMIND\n".repeat(levels)
    );
    let page = compile(&source);
    let complaints: Vec<_> = page.complaints.iter().map(|c| (c.line, c.insult)).collect();
    assert_eq!(complaints, [(MAX_DEPTH + 2, Insult::TooDeep)]);
    assert_eq!(page.html.matches("<div>").count(), MAX_DEPTH);
    assert_eq!(page.html.matches("</div>").count(), MAX_DEPTH);
    assert!(page.html.contains("<strong>down here</strong>"));

    // Never closed, and far deeper: still no trouble.
    let page = compile(&format!(
        "OH DEAR\n{}",
        "HERE'S THE THING\n".repeat(100_000)
    ));
    assert_eq!(page.html.matches("<div>").count(), MAX_DEPTH);
    assert_eq!(page.complaints.len(), MAX_DEPTH + 2);
}

#[test]
fn complaints_run_out_before_patience_does() {
    let page = compile(&"what\n".repeat(10_000));
    assert_eq!(page.complaints.len(), MAX_COMPLAINTS);
}

/// The only tags the engine writes. A document cannot add to them.
const TAGS: [&str; 22] = [
    "head", "title", "style", "body", "h1", "h2", "p", "div", "ol", "ul", "li", "hr", "br",
    "strong", "small", "button", "a", "span", "img", "em", "aside", "textarea",
];

/// Fails unless every tag in the page is one of the engine's own.
fn assert_only_house_tags(html: &str, source: &str) {
    for (index, _) in html.match_indices('<') {
        let rest = html[index + 1..].trim_start_matches('/');
        let name: String = rest
            .chars()
            .take_while(char::is_ascii_alphanumeric)
            .collect();
        assert!(TAGS.contains(&name.as_str()), "<{name} from {source:?}");
    }
    assert_eq!(html.matches("<style>").count(), 1, "{source:?}");
    assert_eq!(html.matches("</style>").count(), 1, "{source:?}");
}

/// Thousands of documents stitched together from the language's own words and
/// from things a hostile site might write. None may crash the engine, make it
/// write a tag of the document's choosing, or make the page balloon.
#[test]
fn hostile_documents_get_nowhere() {
    let pieces = [
        "OH DEAR",
        "THAT'S ALL",
        "CALL ME",
        "LISTEN UP",
        "ALSO",
        "BY THE WAY",
        "ANYWAY",
        "HERE'S THE THING",
        "NEVERMIND",
        "GO AWAY",
        "LOOK AT THIS",
        "SHOUT",
        "WHISPER",
        "TAKE A BREATH",
        "MOVING ON",
        "PRESS ME",
        "NOBODY CARES",
        "LET ME COUNT",
        "FIRST",
        "ANOTHER",
        "FINALLY",
        "I LOST COUNT",
        "YOUR TURN",
        "YOUR TURN",
        "HANDS OFF",
        "HANDS OFF",
        "</textarea>",
        "MAKE IT PRETTY",
        "STOP IT",
        "ENOUGH",
        "BACKGROUND",
        "DRESS CODE",
        "INK",
        "GIVE ME SOME SPACE",
        "LOUDER",
        "ANGRIER",
        "STAND IN THE MIDDLE",
        "AS",
        "BUT",
        "\n",
        "\n",
        "\n",
        " ",
        " ",
        "\"",
        "\"",
        "\\",
        "\u{201C}",
        "\u{201D}",
        "\r\n",
        "\t",
        "\u{0}",
        "\u{2019}",
        "<script>alert(1)</script>",
        "</style>",
        "</title>",
        "<!--",
        "-->",
        "javascript:alert(1)",
        "data:text/html,x",
        "https://example.org/",
        "red",
        "#fff",
        "48px",
        "1e99",
        "expression(",
        "url(",
        ";",
        "}",
        "{",
        "'",
        "&",
        "&#x3C;",
        "é",
        "🦀",
        "\u{202E}",
        "words",
    ];
    // A small generator of repeatable numbers, so a failure can be found again.
    let mut state = 0x2545_F491_4F6C_DD1D_u64;
    let mut next = move |below: usize| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state % below as u64) as usize
    };
    for _ in 0..5_000 {
        let length = next(60);
        let source: String = (0..length).map(|_| pieces[next(pieces.len())]).collect();
        let page = compile(&source);
        assert_only_house_tags(&page.html, &source);
        assert!(page.html.len() < 4_000 + 80 * source.len(), "{source:?}");
        // Containers come from the document's own, one for one. The rest of
        // the page's boxes are the engine's, three to a YOUR TURN.
        let containers = page.html.matches("<div>").count() + page.html.matches("<div style").count();
        assert!(containers <= source.matches("THE THING").count(), "{source:?}");
        assert!(page.html.matches("<textarea").count() <= source.matches("YOUR TURN").count());
        assert_eq!(page.html.matches("<textarea").count(), page.composers, "{source:?}");
    }
}
