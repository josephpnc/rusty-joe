//! Puts every page and frame WebKit wants to open through the address policy:
//! typed addresses, clicked links and redirects alike.

use address_policy::{Address, Refusal, is_test_origin};
use objc2::rc::Retained;
use objc2::{ClassType, msg_send, sel};
use objc2_foundation::{NSObjectProtocol, NSString, NSURL, NSURLRequest};
use objc2_web_kit::{WKNavigation, WKNavigationAction, WKWebView};

/// Where WebKit wants to put the address.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    /// The page itself.
    Page,
    /// A frame inside the page.
    Frame,
    /// A new window. `clicked` is true when the user clicked a link, and
    /// false when a script asked.
    NewWindow { clicked: bool },
}

/// What to do with an address WebKit is about to open.
#[derive(Debug, PartialEq, Eq)]
pub enum Decision {
    /// Let WebKit carry on.
    Allow,
    /// Cancel, and open this address as the page instead.
    Open(Address),
    /// Cancel, and tell the user why.
    Refuse(Refusal),
    /// Cancel and say nothing.
    Ignore,
}

/// Decides on an address in the form WebKit reports it.
pub fn decide(url: &str, target: Target) -> Decision {
    let checked = Address::from_page(url);
    // WebKit writes the scheme in lower case, so the comparison is exact. An
    // address that passed the policy only in another form (`http:` above all)
    // is never let through as it is.
    let as_written = checked.is_ok() && (url.starts_with("https://") || is_test_origin(url));
    match (target, checked) {
        (Target::Page | Target::Frame, Ok(_)) if as_written => Decision::Allow,
        (Target::Page, Ok(address)) => Decision::Open(address),
        (Target::Page, Err(refusal)) => Decision::Refuse(refusal),
        // Pages build empty frames this way all the time. Such a frame belongs
        // to the page that made it and loads nothing from the network.
        (Target::Frame, Err(_)) if matches!(url, "about:blank" | "about:srcdoc") => Decision::Allow,
        (Target::Frame, _) => Decision::Ignore,
        // There is one window. A clicked link opens in it; a script gets nothing.
        (Target::NewWindow { clicked: true }, Ok(address)) => Decision::Open(address),
        (Target::NewWindow { clicked: true }, Err(refusal)) => Decision::Refuse(refusal),
        (Target::NewWindow { clicked: false }, _) => Decision::Ignore,
    }
}

/// Starts loading an approved address, and returns the load.
pub fn open(web_view: &WKWebView, address: &Address) -> Option<Retained<WKNavigation>> {
    let url = NSURL::URLWithString(&NSString::from_str(address.as_str()))?;
    // SAFETY: the request is a valid object. Its address goes through `decide`
    // like any other before WebKit acts on it.
    unsafe { web_view.loadRequest(&NSURLRequest::requestWithURL(&url)) }
}

/// Whether this macOS says which load an address belongs to. Without that, a
/// load the user asked for cannot be told from one a page starts.
pub fn tells_loads_apart() -> bool {
    let class = WKNavigationAction::class();
    class.responds_to(sel!(mainFrameNavigation)) || class.responds_to(sel!(_mainFrameNavigation))
}

/// The load an address WebKit wants to open belongs to. A redirect stays part
/// of the load it redirects; a load that a page starts is a new one.
///
/// `objc2-web-kit` 0.3.2 has no binding for this. `WKNavigationAction.h` in
/// the macOS SDK declares it from macOS 27, and older systems have the same
/// property under the name it had before it was published:
///
/// ```objc
/// @property (nonatomic, readonly, nullable) WKNavigation *mainFrameNavigation API_AVAILABLE(macos(27.0));
/// ```
pub fn load_of(action: &WKNavigationAction) -> Option<Retained<WKNavigation>> {
    // SAFETY: each method exists, as checked just before its call, and
    // returns a WKNavigation or nil.
    unsafe {
        if action.respondsToSelector(sel!(mainFrameNavigation)) {
            msg_send![action, mainFrameNavigation]
        } else if action.respondsToSelector(sel!(_mainFrameNavigation)) {
            msg_send![action, _mainFrameNavigation]
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const POP_UP: Target = Target::NewWindow { clicked: false };
    const NEW_WINDOW_LINK: Target = Target::NewWindow { clicked: true };

    fn opened(decision: Decision) -> String {
        match decision {
            Decision::Open(address) => address.as_str().to_owned(),
            other => panic!("not opened: {other:?}"),
        }
    }

    #[test]
    fn https_pages_and_frames_are_allowed() {
        assert_eq!(
            decide("https://example.com/", Target::Page),
            Decision::Allow
        );
        assert_eq!(
            decide("https://example.com/a?b#c", Target::Frame),
            Decision::Allow
        );
    }

    #[test]
    fn http_pages_are_swapped_for_https() {
        let upgraded = opened(decide("http://example.com/a", Target::Page));
        assert_eq!(upgraded, "https://example.com/a");
        assert_eq!(decide(&upgraded, Target::Page), Decision::Allow);
        assert_eq!(
            decide("http://example.com/", Target::Frame),
            Decision::Ignore
        );
        // An odd spelling is reopened in its normal form, never passed as it is.
        assert_eq!(
            opened(decide("HTTPS://example.com/", Target::Page)),
            "https://example.com/"
        );
    }

    #[test]
    fn everything_else_is_refused() {
        let cases = [
            ("", Refusal::NotAnAddress),
            ("about:blank", Refusal::WrongKind),
            ("file:///etc/passwd", Refusal::WrongKind),
            ("data:text/html,hello", Refusal::WrongKind),
            ("blob:https://example.com/1234", Refusal::WrongKind),
            ("javascript:alert(1)", Refusal::WrongKind),
            ("x-apple.systempreferences:", Refusal::WrongKind),
            ("https://127.0.0.1/", Refusal::NotAnAddress),
            ("https://192.168.1.1/", Refusal::NotAnAddress),
            ("http://router/", Refusal::NotAnAddress),
            ("https://printer.local/", Refusal::NotAnAddress),
            ("https://joe:secret@example.com/", Refusal::ContainsLogin),
        ];
        for (url, refusal) in cases {
            assert_eq!(
                decide(url, Target::Page),
                Decision::Refuse(refusal.clone()),
                "{url:?}"
            );
            assert_eq!(
                decide(url, NEW_WINDOW_LINK),
                Decision::Refuse(refusal),
                "{url:?}"
            );
        }
        for url in [
            "about:config",
            "data:text/html,hello",
            "https://127.0.0.1/",
            "file:///etc/passwd",
        ] {
            assert_eq!(
                decide(url, Target::Frame),
                Decision::Ignore,
                "frame {url:?}"
            );
        }
    }

    #[test]
    fn pages_may_build_empty_frames() {
        assert_eq!(decide("about:blank", Target::Frame), Decision::Allow);
        assert_eq!(decide("about:srcdoc", Target::Frame), Decision::Allow);
    }

    #[test]
    fn there_is_only_one_window() {
        // A clicked link that wants a new window opens in this one.
        assert_eq!(
            opened(decide("https://example.com/a", NEW_WINDOW_LINK)),
            "https://example.com/a"
        );
        assert_eq!(
            opened(decide("http://example.com/a", NEW_WINDOW_LINK)),
            "https://example.com/a"
        );
        // A script that wants one gets nothing, whatever the address.
        for url in [
            "https://example.com/",
            "about:blank",
            "javascript:alert(1)",
            "",
        ] {
            assert_eq!(decide(url, POP_UP), Decision::Ignore, "{url:?}");
        }
    }
}
