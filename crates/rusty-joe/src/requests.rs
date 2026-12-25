//! Keeps pages away from addresses that are not public.
//!
//! The address policy decides which pages and frames open. Everything else a
//! page asks for (pictures, styles, scripts, connections) never comes past
//! the app, so the rules below are handed to WebKit, which applies them
//! itself. They refuse the kinds of address the policy refuses. Without them
//! a page on any site could ask this Mac for a picture, and learn from the
//! answer which services run on it.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use address_policy::LOCAL_SUFFIXES;
use block2::RcBlock;
use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2_foundation::{NSDate, NSError, NSRunLoop, NSString, NSURL};
use objc2_web_kit::{WKContentRuleList, WKContentRuleListStore};

/// Addresses that are not public, as patterns in WebKit's own small dialect.
/// Each is tried against the whole address, which WebKit has normalised by
/// then: `0x7f.1`, for one, already reads `127.0.0.1`.
const NOT_PUBLIC: [&str; 5] = [
    // A name or password in front of the site.
    r"^[a-z]+://[^/?#]*@",
    // IP addresses, in the old form and the new.
    r"^[a-z]+://[0-9.]+[:/]",
    r"^[a-z]+://\[",
    // Names without a dot, such as `localhost` or `router`, and names that
    // end in one.
    r"^[a-z]+://[^/?#.:]+[:/]",
    r"^[a-z]+://[^/?#:]*\.[:/]",
];

/// The rules, in the form WebKit reads. The last one lets pages and frames
/// through untouched, because the address policy has already judged those.
/// Written this way round, a kind of request this list has never heard of is
/// blocked like the rest.
fn rules() -> String {
    let local = LOCAL_SUFFIXES
        .iter()
        .map(|suffix| format!(r"^[a-z]+://([^/?#:]*\.)?{}[:/]", suffix.replace('.', r"\.")));
    let mut rules: Vec<String> = NOT_PUBLIC
        .iter()
        .map(|pattern| (*pattern).to_owned())
        .chain(local)
        .map(|pattern| {
            let pattern = pattern.replace('\\', r"\\");
            format!(r#"{{"trigger":{{"url-filter":"{pattern}"}},"action":{{"type":"block"}}}}"#)
        })
        .collect();
    rules.push(
        r#"{"trigger":{"url-filter":".*","resource-type":["document"]},"action":{"type":"ignore-previous-rules"}}"#
            .to_owned(),
    );
    // The app's own addresses for files the user chose (`files.rs`) have a
    // number where a site's name would be, which the patterns above take for
    // a local name. A page from such a file may ask for the pictures chosen
    // along with it; the app decides which those are. For every other page
    // these addresses stay blocked like the rest.
    let files = crate::files::SCHEME;
    rules.push(format!(
        r#"{{"trigger":{{"url-filter":"^{files}://","if-top-url":["^{files}://"]}},"action":{{"type":"ignore-previous-rules"}}}}"#
    ));
    format!("[{}]", rules.join(","))
}

/// Has WebKit turn the rules into the form it runs. They are made afresh at
/// every launch, so the ones in use are always the ones in this copy of the
/// app. WebKit keeps its working copy in a file; it holds these rules and
/// nothing about any session.
pub fn compile(mtm: MainThreadMarker) -> Result<Retained<WKContentRuleList>, &'static str> {
    let folder = std::env::temp_dir().join("RustyJoe-rules");
    let folder = NSURL::fileURLWithPath(&NSString::from_str(&folder.to_string_lossy()));
    // SAFETY: a valid file address.
    let store = unsafe { WKContentRuleListStore::storeWithURL(Some(&folder), mtm) }
        .ok_or("WebKit has nowhere to keep the rules that block local addresses")?;

    let answer = Rc::new(RefCell::new(None));
    let answered = RcBlock::new({
        let answer = answer.clone();
        move |list: *mut WKContentRuleList, _error: *mut NSError| {
            // SAFETY: WebKit passes the finished rules, or nil if it refused them.
            *answer.borrow_mut() = Some(unsafe { Retained::retain(list) });
        }
    });
    // SAFETY: valid strings, and a block with the signature WebKit declares.
    unsafe {
        store.compileContentRuleListForIdentifier_encodedContentRuleList_completionHandler(
            Some(&NSString::from_str("local-addresses")),
            Some(&NSString::from_str(&rules())),
            Some(&answered),
        );
    }
    // WebKit answers on this thread, so let it work until it has.
    let started = Instant::now();
    loop {
        if let Some(list) = answer.take() {
            return list.ok_or("WebKit turned down the rules that block local addresses");
        }
        if started.elapsed() > Duration::from_secs(10) {
            return Err("WebKit did not finish the rules that block local addresses");
        }
        NSRunLoop::currentRunLoop().runUntilDate(&NSDate::dateWithTimeIntervalSinceNow(0.005));
    }
}
