//! Throws malformed rHTML at the engine. It must never crash, and the page it
//! writes must hold no tag but the engine's own, however the document is put
//! together.

#![no_main]

use hopeless::{MAX_COMPLAINTS, MAX_DEPTH, compile, preview};
use libfuzzer_sys::fuzz_target;

/// The only tags the engine writes.
const TAGS: [&str; 22] = [
    "head", "title", "style", "body", "h1", "h2", "p", "div", "ol", "ul", "li", "hr", "br",
    "strong", "small", "button", "a", "span", "img", "em", "aside", "textarea",
];

/// Fails unless every tag in what the engine wrote is one of its own.
fn only_house_tags(html: &str, source: &str) {
    for (index, _) in html.match_indices('<') {
        let rest = html[index + 1..].trim_start_matches('/');
        let name: String = rest
            .chars()
            .take_while(char::is_ascii_alphanumeric)
            .collect();
        assert!(TAGS.contains(&name.as_str()), "<{name} from {source:?}");
    }
}

/// How many rules a stylesheet has.
fn rules(html: &str) -> usize {
    let sheet = &html[html.find("<style>").unwrap()..html.find("</style>").unwrap()];
    sheet.matches('{').count()
}

fuzz_target!(|source: &str| {
    let page = compile(source);
    let html = &page.html;

    only_house_tags(html, source);
    assert_eq!(html.matches("<style>").count(), 1, "{source:?}");
    assert_eq!(html.matches("</style>").count(), 1, "{source:?}");
    // The page's one stylesheet holds the engine's own rules and at most one
    // for the page, and nothing that reaches outside it.
    let sheet = &html[html.find("<style>").unwrap()..html.find("</style>").unwrap()];
    let plain = compile("OH DEAR\nSHOUT \"plain\"\nTHAT'S ALL").html;
    assert!(rules(html) <= rules(&plain) + 1, "{source:?}");
    assert_eq!(sheet.matches('{').count(), sheet.matches('}').count(), "{source:?}");
    assert!(!sheet.contains(['\\', '@', '(']), "{source:?}");

    assert!(page.complaints.len() <= MAX_COMPLAINTS);
    assert!(html.len() < 4_000 + 80 * source.len(), "{source:?}");
    // Containers come from the document's own, one for one, and a box to
    // write in from each YOUR TURN at most.
    let containers = html.matches("<div>").count() + html.matches("<div style").count();
    assert!(containers <= source.matches("THE THING").count(), "{source:?}");
    assert_eq!(html.matches("<textarea").count(), page.composers, "{source:?}");
    assert!(page.composers <= source.matches("YOUR TURN").count(), "{source:?}");
    // Nothing goes deeper than the limit allows: containers on the page,
    // then the three boxes of a YOUR TURN, then containers in its result.
    let (mut depth, mut deepest) = (0_usize, 0);
    for (index, _) in html.match_indices("div") {
        if html[..index].ends_with("</") {
            depth = depth.saturating_sub(1);
        } else if html[..index].ends_with('<') {
            depth += 1;
            deepest = deepest.max(depth);
        }
    }
    assert!(deepest <= 2 * MAX_DEPTH + 3, "{source:?}");

    // The same text as what someone wrote in a box: a piece of a page, with
    // no stylesheet and no box of its own.
    let piece = preview(source);
    only_house_tags(&piece, source);
    assert!(!piece.contains("<style") && !piece.contains("<textarea"), "{source:?}");
    assert!(piece.len() < 4_000 + 80 * source.len(), "{source:?}");
});
