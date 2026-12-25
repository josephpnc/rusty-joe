//! Throws malformed rHTML at the engine. It must never crash, and the page it
//! writes must hold no tag but the engine's own, however the document is put
//! together.

#![no_main]

use hopeless::{MAX_COMPLAINTS, MAX_DEPTH, compile};
use libfuzzer_sys::fuzz_target;

/// The only tags the engine writes.
const TAGS: [&str; 21] = [
    "head", "title", "style", "body", "h1", "h2", "p", "div", "ol", "ul", "li", "hr", "br",
    "strong", "small", "button", "a", "span", "img", "em", "aside",
];

fuzz_target!(|source: &str| {
    let page = compile(source);
    let html = &page.html;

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
    // The page's one stylesheet holds the engine's four rules and at most one
    // for the page, and nothing that reaches outside it.
    let sheet = &html[html.find("<style>").unwrap()..html.find("</style>").unwrap()];
    assert!(sheet.matches('{').count() <= 5, "{source:?}");
    assert_eq!(sheet.matches('{').count(), sheet.matches('}').count(), "{source:?}");
    assert!(!sheet.contains(['\\', '@', '(']), "{source:?}");

    assert!(page.complaints.len() <= MAX_COMPLAINTS);
    assert!(html.matches("<div").count() <= source.matches("THE THING").count());
    assert!(html.len() < 2_000 + 60 * source.len(), "{source:?}");
    // Containers never go deeper than the limit.
    let (mut depth, mut deepest) = (0_usize, 0);
    for (index, _) in html.match_indices("div") {
        if html[..index].ends_with("</") {
            depth = depth.saturating_sub(1);
        } else if html[..index].ends_with('<') {
            depth += 1;
            deepest = deepest.max(depth);
        }
    }
    assert!(deepest <= MAX_DEPTH, "{source:?}");
});
