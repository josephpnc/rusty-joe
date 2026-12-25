//! What must also hold inside the app's sandbox. The other tests run outside
//! it, where macOS allows more: the check for dangerous sites passed there
//! while the sandbox quietly stopped it in the signed app.
//!
//! `scripts/build.sh` runs this file a second time inside a copy of the signed
//! app, through `scripts/in-sandbox.sh`. Needs the network.

mod common;

use common::{address, browser, title, wait_until};
use objc2::MainThreadMarker;
use rusty_joe::browser::{Problem, Screen};
use rusty_joe::hardening;

fn main() {
    let mtm = MainThreadMarker::new().expect("tests run on the main thread");
    // macOS sets this for every sandboxed program, and for no other.
    let sandboxed = std::env::var_os("APP_SANDBOX_CONTAINER_ID").is_some();
    if std::env::var_os("MUST_BE_SANDBOXED").is_some() {
        assert!(sandboxed, "this run was meant to be inside the sandbox");
    }

    let browser = browser(mtm);
    assert_eq!(hardening::check(browser.web_view()), Ok(()));

    browser.open_typed("example.com");
    wait_until("example.com", || {
        browser.screen() == Screen::Page && title(&browser) == "Example Domain"
    });
    assert_eq!(address(&browser), "https://example.com/");

    // Pages that are on the list of dangerous sites so that browsers can be
    // tested against them. The check asks a macOS service, which the sandbox
    // only lets the app reach because its permissions name that service.
    for page in ["/s/phishing.html", "/s/malware.html"] {
        browser.open_typed(&format!("testsafebrowsing.appspot.com{page}"));
        wait_until(page, || {
            browser.screen() == Screen::Refused(Problem::Dangerous)
        });
    }

    let place = if sandboxed { "inside" } else { "outside" };
    println!("sandbox: all checks passed, {place} the sandbox");
}
