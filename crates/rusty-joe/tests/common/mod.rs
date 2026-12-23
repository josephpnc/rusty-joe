//! Shared by the tests that drive the real WebKit on the main thread.

use std::time::{Duration, Instant};

use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2_foundation::{NSDate, NSPoint, NSRect, NSRunLoop, NSSize};
use rusty_joe::browser::{Browser, Screen};

pub fn browser(mtm: MainThreadMarker) -> Retained<Browser> {
    let frame = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(1200.0, 800.0));
    Browser::new(mtm, frame).expect("a browser with every setting on")
}

/// Lets WebKit work for a while.
pub fn pump(seconds: f64) {
    NSRunLoop::currentRunLoop().runUntilDate(&NSDate::dateWithTimeIntervalSinceNow(seconds));
}

/// Lets WebKit work until `done` says so, or fails after 30 seconds.
#[track_caller]
pub fn wait_until(what: &str, mut done: impl FnMut() -> bool) {
    let started = Instant::now();
    while !done() {
        assert!(
            started.elapsed() < Duration::from_secs(30),
            "timed out waiting for {what}"
        );
        pump(0.05);
    }
}

pub fn title(browser: &Browser) -> String {
    // SAFETY: a plain getter with no arguments.
    let title = unsafe { browser.web_view().title() };
    title.map(|title| title.to_string()).unwrap_or_default()
}

pub fn address(browser: &Browser) -> String {
    // SAFETY: a plain getter with no arguments.
    let url = unsafe { browser.web_view().URL() };
    url.and_then(|url| url.absoluteString())
        .map(|url| url.to_string())
        .unwrap_or_default()
}

/// Whether the browser has finished with whatever it was last asked to load.
#[allow(dead_code)]
pub fn idle(browser: &Browser) -> bool {
    // SAFETY: a plain getter with no arguments.
    browser.screen() != Screen::Loading && !unsafe { browser.web_view().isLoading() }
}
