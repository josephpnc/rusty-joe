//! Lets the page be written in rHTML (Rusty HTML), the markup language of
//! this browser alone.
//!
//! WebKit has never heard of rHTML, so it shows such a document the way any
//! other browser would: as plain text, which runs nothing. Once the text has
//! arrived, the app reads it, has the `hopeless` crate turn it into HTML and
//! CSS, and puts that in the text's place, in the same document. Nothing is
//! loaded again, so the address, the site the page belongs to and the way
//! back all stay WebKit's own, as for any other page.
//!
//! An rHTML page may also hold boxes to write rHTML in (YOUR TURN), each with
//! its result beside it. The page has no script to keep that result up to
//! date, so the app does: a few times a second it asks such a page whether
//! the text in a box has changed, and if so has `hopeless` turn that text
//! into its result and puts it beside the box. The page never calls the
//! app; the app asks.
//!
//! The four scripts below are the only ones the app ever runs in a page. They
//! run apart from the page's own scripts, of which a plain-text document has
//! none, and each first makes sure that the document is rHTML: the first two
//! that it is still shown as plain text, the last two that the app has
//! converted it. An ordinary HTML page can never be touched.

use block2::RcBlock;
use objc2::MainThreadMarker;
use objc2::runtime::AnyObject;
use objc2_foundation::{NSDictionary, NSError, NSString, NSURLResponse};
use objc2_web_kit::{WKContentWorld, WKWebView};

/// The longest document that is converted, in UTF-16 units as the page
/// counts them. A longer one stays on show as plain text. A file on this
/// Mac may be as many bytes long, and is refused if it is longer.
pub const MAX_LENGTH: usize = 256 * 1024;

/// Every script starts with this. It ends them with nothing unless the
/// document is rHTML, by what WebKit was told it is.
const ONLY_RHTML: &str = "\
    const kind = document.contentType, root = document.documentElement;\
    const named = /\\.mess$/i.test(location.pathname);\
    if (kind !== 'text/x-hopeless' && !(kind === 'text/plain' && named)) return null;";

/// The two scripts that convert a document go on with this. It ends them
/// with nothing unless WebKit is still showing the document as plain text,
/// and leaves that text in `text`.
const NOT_YET_A_PAGE: &str = "\
    if (!document.body || root.hasAttribute('data-rhtml')) return null;\
    const text = document.body.textContent;";

/// The two scripts that look after YOUR TURN boxes go on with this. It ends
/// them with nothing unless the app has converted the document, and leaves
/// the boxes in `boxes`.
const ALREADY_A_PAGE: &str = "\
    if (!root.hasAttribute('data-rhtml')) return null;\
    const boxes = document.querySelectorAll('textarea.composer-source');";

/// Whether WebKit's answer to a request is an rHTML document: one sent as
/// rHTML, or a `.mess` file from a server that only knows it as plain text.
pub fn is_rhtml(response: &NSURLResponse) -> bool {
    let kind = response
        .MIMEType()
        .map(|kind| kind.to_string().to_ascii_lowercase());
    let extension = response
        .URL()
        .and_then(|url| url.pathExtension())
        .map(|extension| extension.to_string().to_ascii_lowercase());
    match kind.as_deref() {
        Some(hopeless::MIME_TYPE) => true,
        Some("text/plain") => extension.as_deref() == Some(hopeless::EXTENSION),
        _ => false,
    }
}

/// Asks the page for the text of its rHTML document. `then` hears `None` if
/// the document is not rHTML, is too long, or could not be read.
pub fn read(web_view: &WKWebView, mtm: MainThreadMarker, then: impl Fn(Option<String>) + 'static) {
    let script =
        format!("{ONLY_RHTML}{NOT_YET_A_PAGE} return text.length > {MAX_LENGTH} ? null : text;");
    run(web_view, mtm, &script, &[], then);
}

/// Puts `html` in the place of the document's text, if that text is still
/// `source`: a page that has moved on in the meantime is left alone. `then`
/// hears whether the page was written.
pub fn write(
    web_view: &WKWebView,
    mtm: MainThreadMarker,
    source: &str,
    html: &str,
    then: impl Fn(bool) + 'static,
) {
    let script = format!(
        "{ONLY_RHTML}{NOT_YET_A_PAGE} if (text !== source) return null;\
         root.innerHTML = html; root.setAttribute('data-rhtml', ''); return 'written';"
    );
    let arguments = [("source", source), ("html", html)];
    run(web_view, mtm, &script, &arguments, move |answer| {
        then(answer.is_some())
    });
}

/// Asks the page for a YOUR TURN box whose text is no longer what its result
/// shows: which box it is, counting from none, and the text. `then` hears
/// `None` if there is no such box, or the page is not rHTML. A box holding
/// more text than a page may is left as it is.
pub fn read_box(
    web_view: &WKWebView,
    mtm: MainThreadMarker,
    then: impl Fn(Option<(usize, String)>) + 'static,
) {
    // A box starts out showing the result of the text it started with, which
    // came with the page. `shown` is the script's own note of what a box
    // shows since; the page cannot see or change it.
    let script = format!(
        "{ONLY_RHTML}{ALREADY_A_PAGE}\
         for (let which = 0; which < boxes.length; which++) {{\
           const box = boxes[which];\
           const shown = box.shown === undefined ? box.defaultValue : box.shown;\
           if (box.value !== shown && box.value.length <= {MAX_LENGTH}) return which + '\\n' + box.value;\
         }}\
         return null;"
    );
    run(web_view, mtm, &script, &[], move |answer| {
        then(answer.and_then(|answer| {
            let (which, text) = answer.split_once('\n')?;
            Some((which.parse().ok()?, text.to_owned()))
        }))
    });
}

/// Puts `html` beside the YOUR TURN box numbered `which` as the result of
/// its text, if that text is still `source`. `then` hears whether it was put.
pub fn write_box(
    web_view: &WKWebView,
    mtm: MainThreadMarker,
    which: usize,
    source: &str,
    html: &str,
    then: impl Fn(bool) + 'static,
) {
    let script = format!(
        "{ONLY_RHTML}{ALREADY_A_PAGE}\
         const box = boxes[Number(which)];\
         const result = box && box.parentElement.querySelector('.composer-result');\
         if (!result || box.value !== source) return null;\
         result.innerHTML = html; box.shown = source; return 'written';"
    );
    let which = which.to_string();
    let arguments = [("which", which.as_str()), ("source", source), ("html", html)];
    run(web_view, mtm, &script, &arguments, move |answer| {
        then(answer.is_some())
    });
}

/// Runs one of the two scripts and passes on the text it answers with.
fn run(
    web_view: &WKWebView,
    mtm: MainThreadMarker,
    script: &str,
    arguments: &[(&str, &str)],
    then: impl Fn(Option<String>) + 'static,
) {
    let answered = RcBlock::new(move |answer: *mut AnyObject, _error: *mut NSError| {
        // SAFETY: WebKit passes what the script answered with, or nil.
        let answer = unsafe { answer.as_ref() };
        then(
            answer
                .and_then(|answer| answer.downcast_ref::<NSString>())
                .map(NSString::to_string),
        );
    });
    let names: Vec<_> = arguments
        .iter()
        .map(|(name, _)| NSString::from_str(name))
        .collect();
    let values: Vec<_> = arguments
        .iter()
        .map(|(_, value)| NSString::from_str(value))
        .collect();
    let names: Vec<&NSString> = names.iter().map(|name| &**name).collect();
    let values: Vec<&AnyObject> = values.iter().map(|value| -> &AnyObject { value }).collect();
    // The script gets these as values, never as part of its own text, so
    // nothing in a document can change what the script does.
    let arguments = NSDictionary::from_slices(&names, &values);
    // SAFETY: valid objects, and a block with the signature WebKit declares.
    // No frame means the page itself; the content world is the app's own.
    unsafe {
        web_view.callAsyncJavaScript_arguments_inFrame_inContentWorld_completionHandler(
            &NSString::from_str(script),
            Some(&arguments),
            None,
            &WKContentWorld::defaultClientWorld(mtm),
            Some(&answered),
        );
    }
}
