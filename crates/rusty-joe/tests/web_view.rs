//! Checks on the real WebKit, run on the main thread without the usual test
//! harness. The last one needs the network.

mod common;

use common::{address, browser, title, wait_until};
use objc2::{MainThreadMarker, msg_send};
use objc2_app_kit::{NSMenu, NSMenuItem, NSUserInterfaceItemIdentification};
use objc2_foundation::{NSObject, NSPoint, NSRect, NSSize, NSString};
use objc2_web_kit::{
    WKWebViewConfiguration, WKWebpagePreferences, WKWebpagePreferencesUpgradeToHTTPSPolicy,
    WKWebsiteDataStore,
};
use rusty_joe::browser::Screen;
use rusty_joe::page_view::keep_safe_items;
use rusty_joe::{hardening, protection};

fn main() {
    let mtm = MainThreadMarker::new().expect("tests run on the main thread");
    hardened_settings_pass(mtm);
    removing_any_setting_fails(mtm);
    right_click_menu_is_cut_down(mtm);
    dropped_files_and_links_are_ignored(mtm);
    loads_a_real_page_over_https(mtm);
    println!("web_view: all checks passed");
}

fn frame() -> NSRect {
    NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(800.0, 600.0))
}

fn hardened_settings_pass(mtm: MainThreadMarker) {
    let web_view = hardening::web_view(mtm, frame()).expect("hardened web view");
    assert_eq!(hardening::check(&web_view), Ok(()));
}

/// Each case leaves out, or undoes, exactly one setting.
fn removing_any_setting_fails(mtm: MainThreadMarker) {
    // SAFETY: a constructor without arguments.
    let untouched = unsafe { WKWebViewConfiguration::new(mtm) };
    assert!(hardening::check_configuration(&untouched).is_err());

    let configuration = hardening::configuration(mtm).unwrap();
    // SAFETY: a constructor without arguments, and setters given valid values.
    unsafe {
        let preferences = WKWebpagePreferences::new(mtm);
        preferences.setPreferredHTTPSNavigationPolicy(
            WKWebpagePreferencesUpgradeToHTTPSPolicy::ErrorOnFailure,
        );
        configuration.setDefaultWebpagePreferences(Some(&preferences));
    }
    assert_eq!(
        hardening::check_configuration(&configuration),
        Err("WebKit's protection mode is off")
    );

    let configuration = hardening::configuration(mtm).unwrap();
    // SAFETY: a constructor without arguments.
    let preferences = unsafe { WKWebpagePreferences::new(mtm) };
    protection::switch_on(&preferences).unwrap();
    // SAFETY: a setter given a valid object.
    unsafe { configuration.setDefaultWebpagePreferences(Some(&preferences)) };
    assert_eq!(
        hardening::check_configuration(&configuration),
        Err("pages could fall back to unencrypted http")
    );

    let configuration = hardening::configuration(mtm).unwrap();
    // SAFETY: a setter given a valid object. The on-disk store is only named
    // here; no web view is ever made with it.
    unsafe { configuration.setWebsiteDataStore(&WKWebsiteDataStore::defaultDataStore(mtm)) };
    assert_eq!(
        hardening::check_configuration(&configuration),
        Err("the session would be saved to disk")
    );

    let configuration = hardening::configuration(mtm).unwrap();
    // SAFETY: a setter that takes a bool.
    unsafe {
        configuration
            .preferences()
            .setJavaScriptCanOpenWindowsAutomatically(true)
    };
    assert_eq!(
        hardening::check_configuration(&configuration),
        Err("pages could open windows by themselves")
    );

    let configuration = hardening::configuration(mtm).unwrap();
    // SAFETY: a setter that takes a bool.
    unsafe {
        configuration
            .preferences()
            .setElementFullscreenEnabled(true)
    };
    assert_eq!(
        hardening::check_configuration(&configuration),
        Err("pages could take over the whole screen")
    );

    let configuration = hardening::configuration(mtm).unwrap();
    // SAFETY: a setter that takes a bool.
    unsafe {
        configuration
            .preferences()
            .setFraudulentWebsiteWarningEnabled(false)
    };
    assert_eq!(
        hardening::check_configuration(&configuration),
        Err("sites reported as dangerous would not be checked for")
    );

    let web_view = hardening::web_view(mtm, frame()).unwrap();
    // SAFETY: a setter that takes a bool.
    unsafe { web_view.setInspectable(true) };
    assert_eq!(hardening::check(&web_view), Err("the web inspector is on"));

    let web_view = hardening::web_view(mtm, frame()).unwrap();
    // SAFETY: a setter that takes a bool.
    unsafe { web_view.setAllowsLinkPreview(true) };
    assert_eq!(
        hardening::check(&web_view),
        Err("links could open in a preview window")
    );
}

/// Asks the page view what it would do with something dragged onto it.
fn dropped_files_and_links_are_ignored(mtm: MainThreadMarker) {
    let web_view = hardening::web_view(mtm, frame()).unwrap();
    // Stands in for the drag; the page view never looks at it.
    let drag = NSObject::new();
    // SAFETY: NSView's drag methods, each taking the drag and returning an
    // NSUInteger (the operation; zero is none) or a BOOL.
    unsafe {
        let entered: usize = msg_send![&*web_view, draggingEntered: &*drag];
        let updated: usize = msg_send![&*web_view, draggingUpdated: &*drag];
        let performed: bool = msg_send![&*web_view, performDragOperation: &*drag];
        assert_eq!((entered, updated, performed), (0, 0, false));
    }
}

/// Builds the menu WebKit would offer for a link, by its own item names.
fn right_click_menu_is_cut_down(mtm: MainThreadMarker) {
    let menu = NSMenu::new(mtm);
    for name in [
        "WKMenuItemIdentifierOpenLinkInNewWindow",
        "WKMenuItemIdentifierDownloadLinkedFile",
        "WKMenuItemIdentifierCopy",
        "WKMenuItemIdentifierPaste",
        "WKMenuItemIdentifierDownloadImage",
        "WKMenuItemIdentifierReload",
        "WKMenuItemIdentifierInspectElement",
        "",
    ] {
        let item = NSMenuItem::new(mtm);
        if !name.is_empty() {
            item.setIdentifier(Some(&NSString::from_str(name)));
        }
        menu.addItem(&item);
    }
    keep_safe_items(&menu);
    let left: Vec<String> = menu
        .itemArray()
        .to_vec()
        .iter()
        .map(|item| {
            item.identifier()
                .map(|name| name.to_string())
                .unwrap_or_default()
        })
        .collect();
    assert_eq!(
        left,
        [
            "WKMenuItemIdentifierCopy",
            "WKMenuItemIdentifierPaste",
            "WKMenuItemIdentifierReload"
        ]
    );
}

/// Types the http address and expects the https page, with its real domain on
/// show.
fn loads_a_real_page_over_https(mtm: MainThreadMarker) {
    let browser = browser(mtm);
    assert_eq!(browser.screen(), Screen::Start);
    assert_eq!(browser.shown_host(), "No site open");

    browser.open_typed("http://example.org/");
    assert_eq!(browser.screen(), Screen::Loading);
    wait_until("example.org", || {
        browser.screen() == Screen::Page && !title(&browser).is_empty()
    });
    assert_eq!(address(&browser), "https://example.org/");
    assert_eq!(title(&browser), "Example Domain");
    assert_eq!(browser.shown_host(), "example.org");
    assert_eq!(hardening::check(browser.web_view()), Ok(()));
}
