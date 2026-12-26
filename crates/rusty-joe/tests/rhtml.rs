//! rHTML pages, on the real WebKit: a small web server on this Mac serves
//! `.mess` documents, good, broken and hostile, next to ordinary HTML pages
//! that must come through exactly as they always did.
//!
//! Like the hostile test site in `refusals.rs`, the server is plain http on
//! the one loopback address that test builds let through. One check needs
//! the network.
//!
//! The last checks open rHTML files from this Mac, as File > Open File does
//! once the user has chosen one, and make sure that no page can do the same.

mod common;

use std::cell::RefCell;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::rc::Rc;

use block2::RcBlock;
use common::{address, browser, idle, pump, run_script, title, wait_until};
use objc2::runtime::AnyObject;
use objc2::{MainThreadMarker, msg_send};
use objc2_foundation::{NSError, NSString};
use rusty_joe::browser::{Browser, Problem, Screen};

const SITE: &str = "http://127.0.0.1:8377";

/// The example that ships with the engine.
const HELLO: &str = include_str!("../../hopeless/examples/hello.mess");

/// The composer: an rHTML page with a box to write rHTML in.
const COMPOSER: &str = include_str!("../../hopeless/examples/composer.mess");

const SUCCESS: &str = "Surprisingly, that worked.";

fn main() {
    let mtm = MainThreadMarker::new().expect("tests run on the main thread");
    const {
        assert!(
            address_policy::ALLOWS_TEST_ORIGIN,
            "these tests need the test-origin flag"
        )
    };
    serve();

    an_rhtml_document_becomes_a_page(mtm);
    a_mess_file_sent_as_plain_text_counts_too(mtm);
    the_source_is_never_on_show(mtm);
    mistakes_are_complained_about_and_the_rest_shows(mtm);
    a_hostile_document_runs_nothing(mtm);
    a_document_that_is_too_long_stays_text(mtm);
    reload_back_and_forward_keep_the_page(mtm);
    ordinary_pages_are_left_alone(mtm);
    the_composer_follows_what_is_written(mtm);
    a_chosen_file_becomes_a_page(mtm);
    files_chosen_together_work_together(mtm);
    files_that_are_not_rhtml_are_refused(mtm);
    pages_cannot_reach_files(mtm);
    println!("rhtml: all checks passed");
}

/// Asks the page on show a question, in script, and waits for the answer.
fn ask(browser: &Browser, script: &str) -> String {
    let answer = Rc::new(RefCell::new(None));
    let answered = RcBlock::new({
        let answer = answer.clone();
        move |value: *mut AnyObject, _error: *mut NSError| {
            // SAFETY: WebKit passes what the script answered with, or nil.
            let text = unsafe { value.as_ref() }
                .and_then(|value| value.downcast_ref::<NSString>())
                .map(NSString::to_string);
            *answer.borrow_mut() = Some(text.unwrap_or_else(|| "no answer".to_owned()));
        }
    });
    // SAFETY: a valid string, and a block with the signature WebKit declares.
    unsafe {
        browser
            .web_view()
            .evaluateJavaScript_completionHandler(&NSString::from_str(script), Some(&answered));
    }
    wait_until(script, || answer.borrow().is_some());
    answer.take().unwrap()
}

/// Whether the document on show is rHTML that has been turned into a page.
fn converted(browser: &Browser) -> bool {
    let answer = ask(
        browser,
        "String(document.documentElement.hasAttribute('data-rhtml'))",
    );
    assert!(answer == "true" || answer == "false", "{answer}");
    answer == "true"
}

/// Whether the document at `path` has arrived and the browser has it on
/// show. The document is asked first: WebKit names an address as soon as it
/// is asked for, while the page before it is still the one on show.
fn shows(browser: &Browser, path: &str) -> bool {
    ask(browser, "location.pathname") == path && browser.screen() == Screen::Page
}

/// Opens a page of the test server and waits until the browser has it on
/// show and has nothing left to do.
fn visit(browser: &Browser, path: &str) {
    browser.open_typed(&format!("{SITE}{path}"));
    wait_until(path, || shows(browser, path) && idle(browser));
}

fn press(browser: &Browser, button: &str) {
    // SAFETY: each is one of the browser's actions; its sender may be nil.
    unsafe {
        let nobody = None::<&AnyObject>;
        let _: () = match button {
            "back" => msg_send![browser, goBack: nobody],
            "forward" => msg_send![browser, goForward: nobody],
            _ => msg_send![browser, reloadPage: nobody],
        };
    }
}

fn an_rhtml_document_becomes_a_page(mtm: MainThreadMarker) {
    let browser = browser(mtm);
    visit(&browser, "/hello.mess");
    assert!(converted(&browser));
    wait_until("the title", || title(&browser) == "My First Website");
    assert_eq!(browser.shown_status(), SUCCESS);
    // The page is where it was asked for, under its own site's name.
    assert_eq!(address(&browser), format!("{SITE}/hello.mess"));
    assert_eq!(browser.shown_address(), format!("{SITE}/hello.mess"));
    assert_eq!(browser.shown_host(), "127.0.0.1");

    assert_eq!(
        ask(&browser, "document.querySelector('h1').textContent"),
        "Welcome to my website"
    );
    // The styles took: the heading's own, and the page's.
    let style = "var s = getComputedStyle(document.querySelector('h1'));\
                 [s.fontSize, s.color, s.textAlign].join(' ')";
    assert_eq!(ask(&browser, style), "48px rgb(183, 80, 27) center");
    let style = "var s = getComputedStyle(document.body);\
                 [s.backgroundColor, s.fontFamily, s.paddingTop].join(' ')";
    assert_eq!(
        ask(&browser, style),
        "rgb(255, 255, 240) Arial, sans-serif 20px"
    );
    assert_eq!(
        ask(
            &browser,
            "String(document.querySelectorAll('ol > li').length)"
        ),
        "4"
    );
    assert_eq!(
        ask(&browser, "document.querySelector('a').href"),
        "https://example.org/"
    );
    assert_eq!(
        ask(
            &browser,
            "document.querySelector('img').getAttribute('src')"
        ),
        "cat.jpg"
    );
    // Nothing is left of the text WebKit first made of the document.
    assert_eq!(
        ask(&browser, "String(document.querySelectorAll('pre').length)"),
        "0"
    );
    assert!(!ask(&browser, "document.body.textContent").contains("OH DEAR"));
}

fn a_mess_file_sent_as_plain_text_counts_too(mtm: MainThreadMarker) {
    let browser = browser(mtm);
    visit(&browser, "/plain.mess");
    assert!(converted(&browser));
    wait_until("the title", || title(&browser) == "My First Website");
    assert_eq!(browser.shown_status(), SUCCESS);

    // Letters beyond ASCII survive when the server says how they are written.
    visit(&browser, "/accents.mess");
    assert!(converted(&browser));
    assert_eq!(
        ask(&browser, "document.querySelector('h1').textContent"),
        "Café \u{1F980} \u{201C}fine\u{201D}"
    );
    assert_eq!(browser.shown_status(), SUCCESS);
}

/// The loading screen covers the document until it is a page: the moment the
/// browser says a page is on show, the conversion is already done.
fn the_source_is_never_on_show(mtm: MainThreadMarker) {
    let browser = browser(mtm);
    visit(&browser, "/ok");
    for _ in 0..5 {
        // From a page on the same site, which would otherwise stay on show
        // while the next one loads.
        browser.open_typed(&format!("{SITE}/hello.mess"));
        wait_until("the page", || shows(&browser, "/hello.mess"));
        assert!(converted(&browser));
        visit(&browser, "/ok");
        assert!(!converted(&browser));
    }
}

fn mistakes_are_complained_about_and_the_rest_shows(mtm: MainThreadMarker) {
    let browser = browser(mtm);
    visit(&browser, "/broken.mess");
    assert!(converted(&browser));
    // The first complaint is the status; the page lists them all.
    assert_eq!(browser.shown_status(), "I don't speak whatever that was.");
    assert_eq!(
        ask(&browser, "document.querySelector('h1').textContent"),
        "Still standing"
    );
    let complaints = ask(
        &browser,
        "Array.from(document.querySelectorAll('.damage-control li'))\
         .map(function (li) { return li.textContent }).join(' | ')",
    );
    assert_eq!(
        complaints,
        "Line 2: I don't speak whatever that was. | \
         Line 5: That's not a colour. Be serious. | \
         Line 7: Use your imagination. | \
         Line 8: You started something you couldn't finish. | \
         Line 1: You started something you couldn't finish."
    );

    // Not rHTML at all, only named like it: complaints, and no crash.
    visit(&browser, "/nonsense.mess");
    assert!(converted(&browser));
    assert_eq!(browser.shown_status(), "Have you considered gardening?");

    visit(&browser, "/empty.mess");
    assert!(converted(&browser));
    assert_eq!(browser.shown_status(), "A bold artistic decision.");
}

/// A document that tries to get a script into the page, every way the
/// language might seem to offer.
fn a_hostile_document_runs_nothing(mtm: MainThreadMarker) {
    let browser = browser(mtm);
    visit(&browser, "/hostile.mess");
    assert!(converted(&browser));
    pump(0.5);
    assert_eq!(
        title(&browser),
        "</title><script>document.title='bad'</script>"
    );
    assert_eq!(ask(&browser, "String(document.scripts.length)"), "0");
    assert_eq!(ask(&browser, "String(window.bad)"), "undefined");
    let handlers = "String(Array.from(document.querySelectorAll('*')).filter(function (e) {\
                    return e.getAttributeNames().some(function (n) { return n.startsWith('on') })\
                    }).length)";
    assert_eq!(ask(&browser, handlers), "0");
    // The link that wanted to be a script is only its words.
    assert_eq!(ask(&browser, "String(document.links.length)"), "0");
    assert_eq!(ask(&browser, "String(document.images.length)"), "0");
    assert_eq!(
        ask(
            &browser,
            "String(document.querySelectorAll('iframe, object, embed, form').length)"
        ),
        "0"
    );
    assert_eq!(browser.screen(), Screen::Page);
    assert_eq!(address(&browser), format!("{SITE}/hostile.mess"));
}

fn a_document_that_is_too_long_stays_text(mtm: MainThreadMarker) {
    let browser = browser(mtm);
    visit(&browser, "/long.mess");
    assert!(!converted(&browser));
    assert_eq!(browser.shown_status(), "Done.");
    assert_eq!(
        ask(&browser, "String(document.querySelectorAll('pre').length)"),
        "1"
    );
}

fn reload_back_and_forward_keep_the_page(mtm: MainThreadMarker) {
    let browser = browser(mtm);
    visit(&browser, "/ok");
    visit(&browser, "/hello.mess");
    assert!(converted(&browser));

    let heading = |browser: &Browser| {
        ask(
            browser,
            "String(document.querySelectorAll('h1').length) + document.querySelector('h1').textContent",
        )
    };
    let shows_hello = |browser: &Browser, after: &str| {
        wait_until(after, || shows(browser, "/hello.mess") && idle(browser));
        pump(0.3);
        assert!(converted(browser), "{after}");
        assert_eq!(heading(browser), "1Welcome to my website", "{after}");
    };

    press(&browser, "reload");
    wait_until("the reload to start", || !idle(&browser));
    shows_hello(&browser, "reload");
    assert_eq!(browser.shown_status(), SUCCESS);

    press(&browser, "back");
    wait_until("the page before", || {
        shows(&browser, "/ok") && idle(&browser)
    });
    assert!(!converted(&browser));
    press(&browser, "forward");
    shows_hello(&browser, "forward");

    visit(&browser, "/ok");
    press(&browser, "back");
    shows_hello(&browser, "back");
}

/// Everything that is not rHTML goes the way it always went: WebKit draws
/// it, and the app changes nothing in it.
fn ordinary_pages_are_left_alone(mtm: MainThreadMarker) {
    let browser = browser(mtm);

    // HTML, CSS and a script of the page's own, all at work.
    visit(&browser, "/styled");
    wait_until("the page's script", || {
        title(&browser) == "styled by script"
    });
    assert!(!converted(&browser));
    assert_eq!(browser.shown_status(), "Done.");
    let style = "var s = getComputedStyle(document.querySelector('h1'));\
                 [s.color, s.fontSize, s.textAlign].join(' ')";
    assert_eq!(ask(&browser, style), "rgb(255, 0, 0) 40px center");
    assert_eq!(
        ask(&browser, "getComputedStyle(document.body).backgroundColor"),
        "rgb(0, 0, 128)"
    );
    assert_eq!(
        ask(&browser, "document.querySelector('p').textContent"),
        "A paragraph."
    );

    // An HTML page that quotes rHTML is still an HTML page.
    visit(&browser, "/about-rhtml");
    pump(0.5);
    assert!(!converted(&browser));
    assert_eq!(title(&browser), "about rHTML");
    assert_eq!(browser.shown_status(), "Done.");
    assert_eq!(
        ask(&browser, "document.querySelector('pre').textContent"),
        HELLO
    );
    assert_eq!(
        ask(&browser, "String(document.querySelectorAll('h1').length)"),
        "0"
    );

    // So is one that only has the file name.
    visit(&browser, "/page.mess");
    pump(0.5);
    assert!(!converted(&browser));
    assert_eq!(title(&browser), "html, whatever the name");
    assert_eq!(
        ask(&browser, "document.querySelector('h1').textContent"),
        "LISTEN UP"
    );

    // Plain text that is not named `.mess` stays plain text.
    visit(&browser, "/notes.txt");
    pump(0.5);
    assert!(!converted(&browser));
    assert_eq!(browser.shown_status(), "Done.");
    assert_eq!(
        ask(&browser, "document.querySelector('pre').textContent"),
        HELLO
    );

    // And a real page from the web. Needs the network.
    browser.open_typed("example.org");
    wait_until("example.org", || {
        browser.screen() == Screen::Page && idle(&browser) && title(&browser) == "Example Domain"
    });
    assert!(!converted(&browser));
    assert_eq!(address(&browser), "https://example.org/");
    assert_eq!(browser.shown_host(), "example.org");
    assert_eq!(browser.shown_status(), "Done.");
    assert_eq!(ask(&browser, "document.contentType"), "text/html");
    assert_eq!(
        ask(
            &browser,
            "String(document.querySelectorAll('p').length > 0)"
        ),
        "true"
    );
}

/// Writes into the page's first YOUR TURN box, as typing would leave it.
fn write(browser: &Browser, text: &str) {
    let text = text.replace('\\', "\\\\").replace('\'', "\\'").replace('\n', "\\n");
    run_script(browser, &format!("document.querySelector('textarea').value = '{text}'"));
}

/// The composer page has a box to write rHTML in on the left and what it
/// comes to on the right, and the right keeps up with the left. The page has
/// no script of its own: the app asks it what the box holds.
fn the_composer_follows_what_is_written(mtm: MainThreadMarker) {
    let browser = browser(mtm);
    visit(&browser, "/composer.mess");
    assert!(converted(&browser));
    assert_eq!(browser.shown_status(), SUCCESS);
    assert_eq!(ask(&browser, "String(document.scripts.length)"), "0");

    // Two panels, side by side, and the right one starts out showing what
    // the left one starts out holding.
    let panels = "var a = document.querySelector('.composer > textarea.composer-source').getBoundingClientRect();\
                  var b = document.querySelector('.composer > .composer-result').getBoundingClientRect();\
                  [a.right <= b.left, Math.abs(a.top - b.top) < 2, a.width > 300, b.width > 300,\
                   Math.abs(a.width - b.width) < 2, a.height > 300].join(' ')";
    assert_eq!(ask(&browser, panels), "true true true true true true");
    let heading = "var h = document.querySelector('.composer-result h1'); h ? h.textContent : 'none'";
    assert_eq!(ask(&browser, heading), "Welcome to my website");
    assert!(ask(&browser, "document.querySelector('textarea').value").starts_with("OH DEAR\n"));

    // Written on the left, drawn on the right.
    write(&browser, "OH DEAR\nLISTEN UP \"Typed just now\"\nTHAT'S ALL");
    wait_until("the result to follow", || ask(&browser, heading) == "Typed just now");
    write(&browser, "OH DEAR\nLISTEN UP \"And again\"\nTHAT'S ALL");
    wait_until("the result to follow again", || ask(&browser, heading) == "And again");

    // Mistakes are complained about in the result, as on any page.
    let complaints = "Array.from(document.querySelectorAll('.composer-result .damage-control li'))\
                      .map(function (li) { return li.textContent }).join(' | ')";
    write(&browser, "OH DEAR\nBLINK \"hello\"\nLISTEN UP \"Still here\"");
    wait_until("the complaints", || ask(&browser, heading) == "Still here");
    assert_eq!(
        ask(&browser, complaints),
        "Line 2: I don't speak whatever that was. | Line 1: You started something you couldn't finish."
    );
    // A box in a box is one too many.
    write(&browser, "OH DEAR\nYOUR TURN\nSHOUT \"inner\"\nHANDS OFF\nTHAT'S ALL");
    wait_until("the complaint", || {
        ask(&browser, complaints) == "Line 2: How deep does this rabbit hole go?"
    });
    assert_eq!(ask(&browser, "String(document.querySelectorAll('textarea').length)"), "1");

    // The style of the page being written stays in the result. The composer
    // around it keeps its own.
    let around = ask(&browser, "getComputedStyle(document.body).backgroundColor");
    write(
        &browser,
        "OH DEAR\nMAKE IT PRETTY\nBACKGROUND \"red\"\nINK \"white\"\nSTOP IT\nLISTEN UP \"Loud\"\nTHAT'S ALL",
    );
    let colours = "var s = getComputedStyle(document.querySelector('.composer-page'));\
                   s.backgroundColor + ' ' + s.color";
    wait_until("the style", || ask(&browser, colours) == "rgb(255, 0, 0) rgb(255, 255, 255)");
    assert_eq!(ask(&browser, "getComputedStyle(document.body).backgroundColor"), around);
    assert_eq!(around, "rgb(247, 245, 241)");

    // What is written is only ever drawn. It runs nothing and reaches nothing.
    write(
        &browser,
        "OH DEAR\n<script>window.bad = 1</script>\nLISTEN UP \"</div><img src=x onerror='window.bad = 2'>\"\n\
         GO AWAY \"javascript:window.bad = 3\" AS \"click\"\nGO AWAY \"/ok\" AS \"leave\"\nTHAT'S ALL",
    );
    wait_until("the hostile page", || ask(&browser, heading).starts_with("</div>"));
    pump(0.5);
    assert_eq!(ask(&browser, "String(window.bad)"), "undefined");
    assert_eq!(ask(&browser, "String(document.scripts.length + document.images.length)"), "0");
    // Its one real link is drawn, and leads nowhere while it is being written.
    assert_eq!(
        ask(&browser, "getComputedStyle(document.querySelector('.composer-result a')).pointerEvents"),
        "none"
    );
    assert_eq!(address(&browser), format!("{SITE}/composer.mess"));

    // Away and back: WebKit may bring the page back as it was left, and the
    // result still follows the box.
    visit(&browser, "/ok");
    press(&browser, "back");
    wait_until("the composer again", || shows(&browser, "/composer.mess") && idle(&browser));
    pump(0.5);
    assert!(converted(&browser));
    write(&browser, "OH DEAR\nLISTEN UP \"Back again\"\nTHAT'S ALL");
    wait_until("the result after going back", || ask(&browser, heading) == "Back again");

    // Reload starts over.
    press(&browser, "reload");
    wait_until("the reload to start", || !idle(&browser));
    wait_until("the composer afresh", || {
        shows(&browser, "/composer.mess") && idle(&browser) && converted(&browser)
    });
    wait_until("the starting page", || ask(&browser, heading) == "Welcome to my website");
    write(&browser, "OH DEAR\nLISTEN UP \"After reload\"\nTHAT'S ALL");
    wait_until("the result after reload", || ask(&browser, heading) == "After reload");

    // An HTML page that dresses up as a composer is nobody's business.
    visit(&browser, "/dressed-up");
    write(&browser, "OH DEAR\nLISTEN UP \"Typed\"\nTHAT'S ALL");
    pump(1.5);
    assert_eq!(
        ask(&browser, "document.querySelector('.composer-result').innerHTML"),
        "untouched"
    );
    assert!(!converted(&browser));
}

/// A folder for the files these checks open, made empty.
fn folder() -> std::path::PathBuf {
    let folder = std::env::temp_dir().join(format!("rusty-joe-rhtml-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).expect("a folder for test files");
    folder
}

/// Opens a file the way Open File does, and waits for its page. The file's
/// name must be one that can stand in an address as it is.
fn open(browser: &Browser, path: &std::path::Path) {
    browser.open_file(path);
    let name = format!("/{}", path.file_name().unwrap().to_str().unwrap());
    wait_until("the file's page", || shows(browser, &name) && idle(browser));
}

/// Follows the link with the given words on the page on show, as a click on
/// it would.
fn follow(browser: &Browser, words: &str) {
    let script = format!(
        "Array.from(document.links).find(function (a) {{ return a.textContent === '{words}' }}).click()"
    );
    run_script(browser, &script);
}

/// The smallest picture there is: one clear dot, as a GIF.
const DOT: [u8; 43] = [
    0x47, 0x49, 0x46, 0x38, 0x39, 0x61, 0x01, 0x00, 0x01, 0x00, 0x80, 0x00, 0x00, 0x00, 0x00, 0x00,
    0xFF, 0xFF, 0xFF, 0x21, 0xF9, 0x04, 0x01, 0x00, 0x00, 0x00, 0x00, 0x2C, 0x00, 0x00, 0x00, 0x00,
    0x01, 0x00, 0x01, 0x00, 0x00, 0x02, 0x02, 0x44, 0x01, 0x00, 0x3B,
];

/// Files chosen together are one small site: a page shows the pictures that
/// were chosen with it, and its links lead to the pages that were. What was
/// left out stays out, though it lies in the same folder.
fn files_chosen_together_work_together(mtm: MainThreadMarker) {
    let folder = folder();
    let write = |name: &str, contents: &[u8]| {
        let path = folder.join(name);
        std::fs::write(&path, contents).unwrap();
        path
    };
    let start = write(
        "start.mess",
        b"OH DEAR\nCALL ME \"start\"\nLOOK AT THIS \"dot.gif\"\nLOOK AT THIS \"drawing.svg\"\n\
          LOOK AT THIS \"left-out.gif\"\nGO AWAY \"next.mess\" AS \"next\"\n\
          GO AWAY \"drawing.svg\" AS \"drawing\"\nGO AWAY \"left-out.mess\" AS \"left out\"\nTHAT'S ALL\n",
    );
    let next = write(
        "next.mess",
        b"OH DEAR\nCALL ME \"next\"\nGO AWAY \"start.mess\" AS \"back\"\nTHAT'S ALL\n",
    );
    let dot = write("dot.gif", &DOT);
    // A drawing that would like to run a script. As a picture, it cannot.
    let drawing = write(
        "drawing.svg",
        b"<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"3\" height=\"2\" \
          onload=\"top.document.title = 'bad'\"><script>top.document.title = 'bad'</script></svg>",
    );
    write("left-out.gif", &DOT);
    write("left-out.mess", b"OH DEAR\nCALL ME \"left out\"\nTHAT'S ALL\n");
    write("notes.txt", b"not a page, not a picture");

    // The first page among the chosen files is the one that opens.
    let browser = browser(mtm);
    browser.open_files(&[drawing, folder.join("notes.txt"), start, next, dot]);
    wait_until("the first page", || shows(&browser, "/start.mess") && idle(&browser));
    assert!(converted(&browser));
    assert_eq!(browser.shown_host(), "start.mess");
    assert_eq!(browser.shown_status(), SUCCESS);
    let given = address(&browser);

    // Its pictures: the two that were chosen, and not the one that was not.
    let widths = "Array.from(document.images).map(function (i) { return i.naturalWidth }).join(',')";
    wait_until("the pictures", || ask(&browser, widths) == "1,3,0");
    pump(0.5);
    assert_eq!(title(&browser), "start");

    // Its links: to the page that was chosen with it, and back.
    follow(&browser, "next");
    wait_until("the next page", || shows(&browser, "/next.mess") && idle(&browser));
    assert!(converted(&browser));
    assert_eq!(title(&browser), "next");
    assert_eq!(browser.shown_host(), "next.mess");
    assert_eq!(browser.shown_address(), "");
    follow(&browser, "back");
    wait_until("the first page again", || shows(&browser, "/start.mess") && idle(&browser));
    press(&browser, "back");
    wait_until("the next page again", || shows(&browser, "/next.mess") && idle(&browser));
    press(&browser, "back");
    wait_until("the first page once more", || shows(&browser, "/start.mess") && idle(&browser));
    wait_until("the pictures", || ask(&browser, widths) == "1,3,0");

    // A picture is not a page, and a file that was not chosen is not there.
    let refused = Screen::Refused(Problem::OtherFile);
    for words in ["drawing", "left out"] {
        follow(&browser, words);
        wait_until(words, || browser.screen() == refused);
        pump(0.3);
        assert_eq!(title(&browser), "start", "{words}");
        press(&browser, "back");
        assert_eq!(browser.screen(), Screen::Page, "{words}");
    }

    // A page from another choice gets none of it: not the picture, and not
    // the page by a link of its own making.
    let stranger = write("stranger.mess", b"OH DEAR\nCALL ME \"stranger\"\nTHAT'S ALL\n");
    let picture = given.replace("start.mess", "dot.gif");
    for outsider in ["a page from another choice", "a page from the web"] {
        let browser = browser_at(mtm, outsider, &stranger);
        let script = format!(
            "var i = new Image(); i.onload = function () {{ document.title = 'picture:loaded' }};\
             i.onerror = function () {{ document.title = 'picture:none' }}; i.src = '{picture}'"
        );
        run_script(&browser, &script);
        wait_until(outsider, || title(&browser).starts_with("picture:"));
        assert_eq!(title(&browser), "picture:none", "{outsider}");

        let script = format!(
            "var a = document.createElement('a'); a.href = '{given}'; document.body.append(a); a.click()"
        );
        run_script(&browser, &script);
        wait_until(outsider, || browser.screen() == refused);
        pump(0.3);
        assert_ne!(title(&browser), "start", "{outsider}");
    }
    std::fs::remove_dir_all(&folder).unwrap();
}

/// A browser with a page on show that has no business with anyone's files.
fn browser_at(mtm: MainThreadMarker, which: &str, file: &std::path::Path) -> objc2::rc::Retained<Browser> {
    if which == "a page from the web" {
        return fresh(mtm);
    }
    let browser = browser(mtm);
    open(&browser, file);
    browser
}

fn a_chosen_file_becomes_a_page(mtm: MainThreadMarker) {
    let folder = folder();
    let page = folder.join("My Page.mess");
    std::fs::write(&page, HELLO).unwrap();
    std::fs::write(folder.join("cat.jpg"), b"not really a cat").unwrap();

    let browser = browser(mtm);
    visit(&browser, "/ok");
    browser.open_file(&page);
    // Covered at once, and named after the file.
    assert_eq!(browser.screen(), Screen::Loading);
    assert_eq!(browser.shown_host(), "My Page.mess");
    wait_until("the file's page", || shows(&browser, "/file.mess") && idle(&browser));
    assert!(converted(&browser));
    wait_until("the title", || title(&browser) == "My First Website");
    assert_eq!(browser.shown_status(), SUCCESS);
    assert_eq!(
        ask(&browser, "document.querySelector('h1').textContent"),
        "Welcome to my website"
    );

    // The page is named after its file. Its address is the app's own and
    // says nothing of where the file is, and the address bar shows none.
    assert_eq!(browser.shown_host(), "My Page.mess");
    assert_eq!(browser.shown_address(), "");
    let given = address(&browser);
    assert!(given.starts_with("rhtml://") && given.ends_with("/file.mess"), "{given}");
    assert!(!given.contains("rusty-joe") && !given.contains("Page"), "{given}");
    assert_eq!(ask(&browser, "String(document.scripts.length)"), "0");
    // Nothing beside the chosen file is served, its own folder included.
    let picture = "var i = document.querySelector('img'); String(i.complete && i.naturalWidth)";
    assert_eq!(ask(&browser, picture), "0");

    // Reload reads the file again, as it is now.
    std::fs::write(&page, "OH DEAR\nCALL ME \"Changed\"\nLISTEN UP \"Second draft\"\nTHAT'S ALL\n")
        .unwrap();
    press(&browser, "reload");
    wait_until("the changed file", || {
        browser.screen() == Screen::Page
            && idle(&browser)
            && ask(&browser, "String(document.querySelector('h1').textContent)") == "Second draft"
    });
    assert!(converted(&browser));
    assert_eq!(browser.shown_host(), "My Page.mess");
    assert_eq!(browser.shown_status(), SUCCESS);

    // On to the web and back again.
    visit(&browser, "/again");
    assert_eq!(browser.shown_host(), "127.0.0.1");
    assert_eq!(browser.shown_address(), format!("{SITE}/again"));
    press(&browser, "back");
    wait_until("the file's page again", || shows(&browser, "/file.mess") && idle(&browser));
    pump(0.3);
    assert!(converted(&browser));
    assert_eq!(ask(&browser, "document.querySelector('h1').textContent"), "Second draft");
    assert_eq!(browser.shown_host(), "My Page.mess");
    assert_eq!(browser.shown_address(), "");
    press(&browser, "forward");
    wait_until("the web page again", || shows(&browser, "/again") && idle(&browser));
    assert_eq!(browser.shown_host(), "127.0.0.1");

    // A file with mistakes is still a page, with its complaints.
    let broken = folder.join("broken.mess");
    std::fs::write(&broken, "OH DEAR\nBLINK \"hello\"\nLISTEN UP \"Still standing\"\n").unwrap();
    open(&browser, &broken);
    assert_eq!(browser.shown_status(), "I don't speak whatever that was.");
    assert_eq!(ask(&browser, "document.querySelector('h1').textContent"), "Still standing");
    std::fs::remove_dir_all(&folder).unwrap();
}

fn files_that_are_not_rhtml_are_refused(mtm: MainThreadMarker) {
    let folder = folder();
    let refused = Screen::Refused(Problem::BadFile);

    // By name: nothing but `.mess` is so much as read.
    for name in ["page.html", "notes.txt", "picture.svg", "page"] {
        let path = folder.join(name);
        std::fs::write(&path, "<title>bad</title><script>document.title = 'bad'</script>").unwrap();
        let browser = fresh(mtm);
        browser.open_file(&path);
        assert_eq!(browser.screen(), refused, "{name}");
        assert!(browser.shown_status().starts_with("Refused."), "{name}");
        pump(0.3);
        assert_eq!(title(&browser), "ok", "{name}");
        // Going back shows the page that was there before.
        press(&browser, "back");
        assert_eq!(browser.screen(), Screen::Page, "{name}");
        assert_eq!(browser.shown_host(), "127.0.0.1", "{name}");
    }

    // By what is in it: not there, not text, or too long.
    let missing = folder.join("missing.mess");
    let not_text = folder.join("not-text.mess");
    std::fs::write(&not_text, [0xFF, 0xFE, 0x00, 0x01]).unwrap();
    let too_long = folder.join("too-long.mess");
    std::fs::write(&too_long, format!("OH DEAR\n{}", "SHOUT \"again\"\n".repeat(20_000))).unwrap();
    for path in [&missing, &not_text, &too_long] {
        let browser = fresh(mtm);
        browser.open_file(path);
        wait_until("the refusal", || browser.screen() == refused);
        pump(0.3);
        assert_eq!(browser.screen(), refused, "{path:?}");
        assert_eq!(browser.shown_host(), "No site open", "{path:?}");
        assert_eq!(title(&browser), "ok", "{path:?}");
    }

    // An HTML page under a `.mess` name is shown as the text it is, with
    // complaints, and runs nothing.
    let disguised = folder.join("disguised.mess");
    std::fs::write(&disguised, "<title>bad</title><script>document.title = 'bad'</script>").unwrap();
    let browser = fresh(mtm);
    open(&browser, &disguised);
    pump(0.5);
    assert!(converted(&browser));
    assert_ne!(title(&browser), "bad");
    assert_eq!(ask(&browser, "String(document.scripts.length)"), "0");
    assert_eq!(browser.shown_status(), "Have you considered gardening?");
    std::fs::remove_dir_all(&folder).unwrap();
}

/// The user's files are the user's to open. No page gets to one: not a page
/// from the web, even if it knows a file's address, and not a page from
/// another file.
fn pages_cannot_reach_files(mtm: MainThreadMarker) {
    let folder = folder();
    let page = folder.join("page.mess");
    std::fs::write(&page, "OH DEAR\nCALL ME \"secret\"\nGO AWAY \"other.mess\" AS \"next\"\nTHAT'S ALL\n")
        .unwrap();
    std::fs::write(folder.join("other.mess"), "OH DEAR\nCALL ME \"other\"\nTHAT'S ALL\n").unwrap();
    let refused = Screen::Refused(Problem::OtherFile);

    let browser = browser(mtm);
    open(&browser, &page);
    let given = address(&browser);
    assert_eq!(title(&browser), "secret");

    // The file's own link to its neighbour, clicked.
    run_script(&browser, "document.querySelector('a').click()");
    wait_until("the refusal", || browser.screen() == refused);
    pump(0.3);
    assert_eq!(title(&browser), "secret");
    press(&browser, "back");
    assert_eq!(browser.screen(), Screen::Page);
    assert_eq!(browser.shown_host(), "page.mess");

    // A page from the web that knows the address sends the user there: by
    // script, by a link, and by a redirect.
    for how in ["script", "link", "redirect"] {
        let browser = fresh(mtm);
        match how {
            "script" => run_script(&browser, &format!("location.href = '{given}'")),
            "link" => run_script(
                &browser,
                &format!("var a = document.createElement('a'); a.href = '{given}'; document.body.append(a); a.click()"),
            ),
            _ => browser.open_typed(&format!("{SITE}/redirect?{given}")),
        }
        wait_until(how, || browser.screen() != Screen::Page || !idle(&browser));
        wait_until(how, || idle(&browser));
        pump(0.5);
        // WebKit may drop some of these before asking, so only the outcome
        // is checked: the file is not on show, and nothing names it.
        assert_ne!(title(&browser), "secret", "{how}");
        assert_ne!(browser.shown_host(), "page.mess", "{how}");
        assert!(
            matches!(browser.screen(), Screen::Page | Screen::Refused(_)),
            "{how}: {:?}",
            browser.screen()
        );
        if browser.screen() == Screen::Page {
            assert_eq!(title(&browser), "ok", "{how}");
        }
    }
    let browser = fresh(mtm);
    run_script(&browser, &format!("location.href = '{given}'"));
    wait_until("the refusal", || browser.screen() == refused);

    // Nor does it get the file as part of itself: a picture, a frame, or
    // something its script fetches.
    let browser = fresh(mtm);
    let script = format!(
        "var got = [];\
         var done = function (what) {{ got.push(what); document.title = got.sort().join(' ') }};\
         var i = new Image(); i.onload = function () {{ done('picture:loaded') }};\
         i.onerror = function () {{ done('picture:none') }}; i.src = '{given}';\
         fetch('{given}').then(function (r) {{ return r.text() }})\
         .then(function (t) {{ done('fetch:' + t.length) }}, function () {{ done('fetch:none') }});\
         var f = document.createElement('iframe'); f.src = '{given}'; document.body.append(f);\
         setTimeout(function () {{\
           var inside = 'hidden'; try {{ inside = f.contentDocument.body.textContent.length }} catch (e) {{}}\
           done('frame:' + inside) }}, 1500)"
    );
    run_script(&browser, &script);
    wait_until("the page's attempts", || title(&browser).starts_with("fetch:") && title(&browser).contains("frame:"));
    assert_eq!(title(&browser), "fetch:none frame:0 picture:none");
    assert_eq!(browser.screen(), Screen::Page);
    std::fs::remove_dir_all(&folder).unwrap();
}

/// A browser with a page of the test server on show.
fn fresh(mtm: MainThreadMarker) -> objc2::rc::Retained<Browser> {
    let browser = browser(mtm);
    visit(&browser, "/ok");
    browser
}

fn serve() {
    let listener = TcpListener::bind("127.0.0.1:8377").expect("port 8377 is free");
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            std::thread::spawn(move || {
                let mut line = String::new();
                if BufReader::new(&stream).read_line(&mut line).is_ok() {
                    let path = line.split(' ').nth(1).unwrap_or("/");
                    if let Some(to) = path.strip_prefix("/redirect?") {
                        let head = format!(
                            "HTTP/1.1 302 Found\r\nLocation: {to}\r\nContent-Length: 0\r\n\
                             Connection: close\r\n\r\n"
                        );
                        let _ = (&stream).write_all(head.as_bytes());
                        return;
                    }
                    let (kind, body) = respond(path);
                    let head = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: {kind}\r\nContent-Length: {}\r\n\
                         Cache-Control: no-store\r\nConnection: close\r\n\r\n",
                        body.len()
                    );
                    let _ = (&stream).write_all(head.as_bytes());
                    let _ = (&stream).write_all(body.as_bytes());
                }
            });
        }
    });
}

/// The kind of document the server says a path is, and the document.
fn respond(path: &str) -> (&'static str, String) {
    let rhtml = "text/x-hopeless; charset=utf-8";
    let html = "text/html; charset=utf-8";
    let text = "text/plain; charset=utf-8";
    match path {
        "/hello.mess" => (rhtml, HELLO.to_owned()),
        "/plain.mess" => (text, HELLO.to_owned()),
        "/accents.mess" => (
            text,
            "OH DEAR\nLISTEN UP \u{201C}Café \u{1F980} \\\u{201C}fine\\\u{201D}\u{201D}\nTHAT\u{2019}S ALL\n"
                .to_owned(),
        ),
        "/broken.mess" => (
            rhtml,
            "OH DEAR\nBLINK \"hello\"\nLISTEN UP \"Still standing\"\nSHOUT \"loud\" BUT\n\
             ANGRIER \"furious\"\nENOUGH\nLOOK AT THIS\nBY THE WAY\nnever closed\n"
                .to_owned(),
        ),
        "/nonsense.mess" => (text, "Dear diary,\ntoday I invented a language.\n".to_owned()),
        "/empty.mess" => (rhtml, String::new()),
        "/hostile.mess" => (
            rhtml,
            "OH DEAR\n\
             CALL ME \"</title><script>document.title='bad'</script>\"\n\
             LISTEN UP \"<img src=x onerror=\\\"window.bad=1\\\">\"\n\
             BY THE WAY\n<script>window.bad=2</script><iframe src=/ok></iframe>\nANYWAY\n\
             GO AWAY \"javascript:window.bad=3\" AS \"click\"\n\
             GO AWAY \"/ok\\\" onmouseover=\\\"window.bad=4\" AS \"hover\"\n\
             LOOK AT THIS \"data:image/svg+xml,<svg onload='window.bad=5'>\"\n\
             MAKE IT PRETTY\n\
             BACKGROUND \"red;}</style><script>window.bad=6</script>\"\n\
             DRESS CODE \"x'</style><script>window.bad=7</script>\"\n\
             STOP IT\n\
             PRESS ME \"<form action=/ok><input name=password>\"\n\
             THAT'S ALL\n"
                .to_owned(),
        ),
        "/long.mess" => (rhtml, format!("OH DEAR\n{}THAT'S ALL\n", "SHOUT \"again\"\n".repeat(20_000))),
        "/composer.mess" => (rhtml, COMPOSER.to_owned()),
        // An HTML page dressed as a composer. The app has no business in it.
        "/dressed-up" => (
            html,
            "<title>dressed up</title><div class=\"composer\">\
             <textarea class=\"composer-source\">OH DEAR</textarea>\
             <div class=\"composer-result\">untouched</div></div>"
                .to_owned(),
        ),
        "/ok" => (html, "<title>ok</title>ok".to_owned()),
        "/again" => (html, "<title>again</title>again".to_owned()),
        "/styled" => (
            html,
            "<!doctype html><title>styled</title>\
             <style>body { background: navy } h1 { color: red; font-size: 40px; text-align: center }</style>\
             <h1>A heading</h1><p>A paragraph.</p>\
             <script>document.title = 'styled by script'</script>"
                .to_owned(),
        ),
        "/about-rhtml" => (html, format!("<title>about rHTML</title><pre>{HELLO}</pre>")),
        "/page.mess" => (
            html,
            "<title>html, whatever the name</title><h1>LISTEN UP</h1>OH DEAR THAT'S ALL".to_owned(),
        ),
        "/notes.txt" => (text, HELLO.to_owned()),
        _ => (html, "<title>not found</title>".to_owned()),
    }
}
