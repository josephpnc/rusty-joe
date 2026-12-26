//! The web view itself: WebKit's own, with the right-click menu cut down and
//! dropped files and links ignored.

use block2::RcBlock;
use objc2::runtime::AnyObject;
use objc2::{ClassType, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{NSMenu, NSResponder, NSUserInterfaceItemIdentification, NSView};
use objc2_foundation::NSObject;
use objc2_web_kit::WKWebView;

/// The only right-click commands that stay, by the names WebKit gives them.
/// Everything else goes, including downloads, new windows and the inspector.
const SAFE_MENU_ITEMS: [&str; 3] = [
    "WKMenuItemIdentifierCopy",
    "WKMenuItemIdentifierPaste",
    "WKMenuItemIdentifierReload",
];

define_class!(
    // SAFETY: WKWebView allows subclassing, and PageView has no Drop.
    #[unsafe(super(WKWebView, NSView, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "RustyJoePageView"]
    pub struct PageView;

    // SAFETY: each method matches the AppKit method it overrides. The drag
    // sender and the event are objects, and a drag operation is an NSUInteger.
    impl PageView {
        #[unsafe(method(willOpenMenu:withEvent:))]
        fn will_open_menu(&self, menu: &NSMenu, _event: &AnyObject) {
            keep_safe_items(menu);
        }

        /// Zero is "no operation": nothing dragged over the page is accepted.
        #[unsafe(method(draggingEntered:))]
        fn dragging_entered(&self, _sender: &AnyObject) -> usize {
            0
        }

        #[unsafe(method(draggingUpdated:))]
        fn dragging_updated(&self, _sender: &AnyObject) -> usize {
            0
        }

        #[unsafe(method(performDragOperation:))]
        fn perform_drag_operation(&self, _sender: &AnyObject) -> bool {
            false
        }
    }
);

/// Whether WebKit has laid its own warning over the page: the one it shows for
/// a site on the system's list of those reported for phishing or malware.
///
/// WebKit has no public way to ask, so this looks for the warning itself, a
/// view WebKit puts straight inside the web view and names `_WKWarningView`.
/// Should that name change, `tests/refusals.rs` fails on the test pages that
/// are on the list for this purpose.
pub fn has_warning(web_view: &WKWebView) -> bool {
    web_view
        .subviews()
        .to_vec()
        .iter()
        .any(|view| view.class().name().to_string_lossy().contains("Warning"))
}

/// Whether this macOS says when a page has been drawn. Without that, the
/// picture of the page before could sit under the name of the next.
pub fn tells_when_drawn() -> bool {
    WKWebView::class().responds_to(sel!(_doAfterNextPresentationUpdate:))
}

/// Calls `then` once WebKit has drawn the page the web view holds and put the
/// picture in the window. For a page that has only just arrived, that is the
/// first moment the web view no longer shows the page before it.
///
/// WebKit has no public way to ask. `WKWebViewPrivate.h` in WebKit's source
/// declares this one, and [`tells_when_drawn`] checks that it is there:
///
/// ```objc
/// - (void)_doAfterNextPresentationUpdate:(void (^)(void))updateBlock;
/// ```
pub fn when_drawn(web_view: &WKWebView, then: impl Fn() + 'static) {
    let then = RcBlock::new(then);
    // SAFETY: the method exists, as checked before the browser was built. It
    // takes a block with no arguments and keeps its own copy.
    let _: () = unsafe { msg_send![web_view, _doAfterNextPresentationUpdate: &*then] };
}

/// Removes every menu item that is not on the short list.
pub fn keep_safe_items(menu: &NSMenu) {
    for item in menu.itemArray().to_vec() {
        let safe = item
            .identifier()
            .is_some_and(|name| SAFE_MENU_ITEMS.contains(&name.to_string().as_str()));
        if !safe {
            menu.removeItem(&item);
        }
    }
}
