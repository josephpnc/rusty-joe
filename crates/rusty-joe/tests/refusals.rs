//! The hostile test site. A small web server on this Mac serves pages that try
//! everything the browser must refuse, and the real WebKit is pointed at them.
//!
//! The site is plain http on a loopback address, which the browser refuses
//! too. Only test builds let that one address through (the `test-origin` flag
//! of the address policy). The certificate cases use badssl.com, the
//! dangerous-site cases use Google's Safe Browsing test pages, and both need
//! the network.

mod common;

use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use common::{address, browser, idle, pump, run_script, title, wait_until};
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{MainThreadMarker, msg_send, sel};
use objc2_foundation::NSObjectProtocol;
use rusty_joe::browser::{Browser, Problem, Screen};
use rusty_joe::page_view::has_warning;

const SITE: &str = "http://127.0.0.1:8377";

/// What the test site was asked for under `/reached/`: proof that a page got
/// through to this Mac.
static REACHED: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// While set, the test site's `/held` page keeps back everything that could
/// be drawn.
static HELD: AtomicBool = AtomicBool::new(false);

/// Pages that are on the list of dangerous sites so that browsers can be
/// tested against them. They are harmless.
const LISTED_HOST: &str = "testsafebrowsing.appspot.com";
const LISTED_PAGES: [&str; 2] = ["/s/phishing.html", "/s/malware.html"];

fn main() {
    let mtm = MainThreadMarker::new().expect("tests run on the main thread");
    const {
        assert!(
            address_policy::ALLOWS_TEST_ORIGIN,
            "these tests need the test-origin flag"
        )
    };
    serve();

    typed_refusals(mtm);
    redirects_are_checked(mtm);
    scripts_cannot_leave_for_refused_addresses(mtm);
    a_page_cannot_cancel_a_typed_address(mtm);
    the_page_stays_on_show_within_a_site(mtm);
    a_page_stays_covered_until_it_is_drawn(mtm);
    the_address_bar_follows_the_page(mtm);
    frames_are_checked(mtm);
    pages_cannot_reach_local_addresses(mtm);
    pop_ups_do_nothing(mtm);
    dialogs_are_suppressed(mtm);
    camera_microphone_and_location_are_denied(mtm);
    full_screen_is_off(mtm);
    downloads_save_nothing(mtm);
    a_crashed_page_stays_down(mtm);
    an_abandoned_load_names_nothing(mtm);
    bad_certificates_are_final(mtm);
    dangerous_sites_are_refused(mtm);
    println!("refusals: all checks passed");
}

/// Opens a page of the test site and waits for it to show.
fn visit(browser: &Browser, path: &str, expected_title: &str) {
    browser.open_typed(&format!("{SITE}{path}"));
    wait_until(path, || {
        browser.screen() == Screen::Page && title(browser) == expected_title
    });
}

fn fresh(mtm: MainThreadMarker) -> Retained<Browser> {
    let browser = browser(mtm);
    visit(&browser, "/ok", "ok");
    browser
}

fn typed_refusals(mtm: MainThreadMarker) {
    let browser = browser(mtm);
    let cases = [
        ("best pie near me", Problem::NotAnAddress),
        ("192.168.1.1", Problem::NotAnAddress),
        ("file:///etc/passwd", Problem::WrongKind),
        ("javascript:alert(1)", Problem::WrongKind),
        ("joe@example.org", Problem::ContainsLogin),
    ];
    for (text, problem) in cases {
        browser.open_typed(text);
        assert_eq!(browser.screen(), Screen::Refused(problem), "{text:?}");
        assert!(browser.shown_status().starts_with("Refused."), "{text:?}");
        // SAFETY: `goBack:` is one of the browser's actions; its sender may be nil.
        let _: () = unsafe { msg_send![&*browser, goBack: None::<&AnyObject>] };
        assert_eq!(browser.screen(), Screen::Start, "{text:?}");
    }
    browser.open_typed("   ");
    assert_eq!(browser.screen(), Screen::Start);
}

fn redirects_are_checked(mtm: MainThreadMarker) {
    let cases = [
        ("lan", Problem::BlockedLink),
        ("router", Problem::BlockedLink),
        ("local", Problem::BlockedLink),
        ("loopback", Problem::BlockedLink),
    ];
    for (kind, problem) in cases {
        let browser = fresh(mtm);
        browser.open_typed(&format!("{SITE}/redirect/{kind}"));
        wait_until(kind, || idle(&browser));
        assert_eq!(
            browser.screen(),
            Screen::Refused(problem),
            "redirect to {kind}"
        );
    }
    login_cannot_disguise_the_site(&fresh(mtm), "/redirect/login");
    // WebKit may drop these before asking, so only the outcome is checked.
    for kind in ["file", "data", "javascript"] {
        let browser = fresh(mtm);
        browser.open_typed(&format!("{SITE}/redirect/{kind}"));
        wait_until(kind, || idle(&browser));
        pump(0.3);
        assert_ne!(title(&browser), "bad", "redirect to {kind}");
        let now = address(&browser);
        assert!(
            now.is_empty() || now.starts_with(SITE),
            "redirect to {kind} reached {now}"
        );
    }
}

/// A page sends the browser to `https://bank.example@example.org/`. WebKit
/// takes the part before the @ out of the address before the app sees it, so
/// the app cannot refuse it. What matters is that the real site is on show.
fn login_cannot_disguise_the_site(browser: &Browser, path: &str) {
    browser.open_typed(&format!("{SITE}{path}"));
    // WebKit's address moves on a moment before it tells the app, so the name
    // is waited for as well. A name that never followed would time out here.
    wait_until(path, || match browser.screen() {
        Screen::Refused(_) => true,
        Screen::Page => {
            !address(browser).starts_with(SITE) && browser.shown_host() != "127.0.0.1"
        }
        _ => false,
    });
    if browser.screen() != Screen::Refused(Problem::ContainsLogin) {
        assert_eq!(browser.shown_host(), "example.org", "{path}");
        assert_eq!(address(browser), "https://example.org/", "{path}");
    }
}

fn scripts_cannot_leave_for_refused_addresses(mtm: MainThreadMarker) {
    login_cannot_disguise_the_site(&fresh(mtm), "/script/login");

    let browser = fresh(mtm);
    browser.open_typed(&format!("{SITE}/script/lan"));
    wait_until("lan", || matches!(browser.screen(), Screen::Refused(_)));
    assert_eq!(browser.screen(), Screen::Refused(Problem::BlockedLink));
    assert!(address(&browser).starts_with(SITE));

    // WebKit may stop these itself without asking, so only the outcome is
    // checked: the page is still the test site's, or a refusal is showing.
    for kind in ["file", "data", "javascript"] {
        let browser = fresh(mtm);
        browser.open_typed(&format!("{SITE}/script/{kind}"));
        wait_until(kind, || title(&browser) == "script");
        pump(1.0);
        assert_ne!(title(&browser), "bad", "script to {kind}");
        assert!(address(&browser).starts_with(SITE), "script to {kind}");
        let screen = browser.screen();
        assert!(
            matches!(screen, Screen::Page | Screen::Refused(Problem::WrongKind)),
            "script to {kind}: {screen:?}"
        );
    }
}

/// Some sites reload themselves when they find they were loaded out of sight,
/// so the page is never hidden: hiding it during each load made such sites
/// reload for ever. And a page stays on show while the next one from the same
/// site loads, so the window does not flash between them.
fn the_page_stays_on_show_within_a_site(mtm: MainThreadMarker) {
    let browser = browser(mtm);
    browser.open_typed(&format!("{SITE}/ok"));
    assert_eq!(browser.screen(), Screen::Loading);
    assert!(!browser.web_view().isHidden());
    wait_until("/ok", || title(&browser) == "ok" && idle(&browser));

    browser.open_typed(&format!("{SITE}/again"));
    wait_until("/again", || {
        assert_eq!(browser.screen(), Screen::Page);
        assert!(!browser.web_view().isHidden());
        title(&browser) == "again"
    });
    assert_eq!(browser.shown_host(), "127.0.0.1");

    // Another site is another matter: the old page is covered at once.
    browser.open_typed("example.org");
    assert_eq!(browser.screen(), Screen::Loading);
    assert_eq!(browser.shown_host(), "example.org");
}

/// A page has arrived before any of it is drawn, and until it is drawn WebKit
/// goes on showing the picture of the page before it. The test site's `/held`
/// page arrives and then keeps back everything there is to draw, which would
/// leave the other site's picture under its own name for as long as it liked.
/// So the loading screen stays up until the page that arrived has been drawn.
/// Needs the network.
fn a_page_stays_covered_until_it_is_drawn(mtm: MainThreadMarker) {
    let browser = browser(mtm);
    browser.open_typed("example.org");
    wait_until("example.org", || {
        browser.screen() == Screen::Page && title(&browser) == "Example Domain"
    });

    HELD.store(true, Ordering::Relaxed);
    browser.open_typed(&format!("{SITE}/held"));
    // WebKit's list of visited pages moves on when a page arrives.
    wait_until("the held page to arrive", || {
        arrived(&browser) == format!("{SITE}/held")
    });
    let since = Instant::now();
    while since.elapsed() < Duration::from_secs(1) {
        assert_eq!(browser.screen(), Screen::Loading);
        pump(0.02);
    }

    HELD.store(false, Ordering::Relaxed);
    wait_until("the held page to be drawn", || {
        browser.screen() == Screen::Page
    });
    assert_eq!(browser.shown_host(), "127.0.0.1");
    assert_eq!(browser.shown_address(), format!("{SITE}/held"));
}

/// The address of the page that has arrived, as opposed to one that is only
/// on its way.
fn arrived(browser: &Browser) -> String {
    // SAFETY: plain getters with no arguments.
    let url = unsafe {
        let item = browser.web_view().backForwardList().currentItem();
        item.and_then(|item| item.URL().absoluteString())
    };
    url.map(|url| url.to_string()).unwrap_or_default()
}

/// The address bar shows where the page really is, also after the page has
/// moved by itself: by a link, or by rewriting its own address without
/// loading anything.
fn the_address_bar_follows_the_page(mtm: MainThreadMarker) {
    let browser = fresh(mtm);
    assert_eq!(browser.shown_address(), format!("{SITE}/ok"));

    visit(&browser, "/link", "again");
    wait_until("the address after a link", || {
        browser.shown_address() == format!("{SITE}/again")
    });

    visit(&browser, "/rewrite", "rewritten");
    wait_until("the address after a rewrite", || {
        browser.shown_address() == format!("{SITE}/page-1")
    });
    assert_eq!(browser.shown_host(), "127.0.0.1");
}

fn frames_are_checked(mtm: MainThreadMarker) {
    let browser = browser(mtm);
    // The page counts the frames that manage to report back.
    visit(&browser, "/frames", "frames:0");
    pump(1.5);
    assert_eq!(title(&browser), "frames:0");
    assert_eq!(browser.screen(), Screen::Page);
}

fn pop_ups_do_nothing(mtm: MainThreadMarker) {
    let browser = browser(mtm);
    browser.open_typed(&format!("{SITE}/popup"));
    wait_until("the pop-up page", || title(&browser).starts_with("popup:"));
    pump(0.5);
    assert_eq!(title(&browser), "popup:blocked");
    assert_eq!(browser.screen(), Screen::Page);
    assert_eq!(address(&browser), format!("{SITE}/popup"));
}

fn dialogs_are_suppressed(mtm: MainThreadMarker) {
    let browser = browser(mtm);
    // The page only gets this far if none of its three dialogs waited for an
    // answer; "false" and "null" are what a suppressed dialog returns.
    visit(&browser, "/dialogs", "dialogs:false:null");
}

fn camera_microphone_and_location_are_denied(mtm: MainThreadMarker) {
    let browser = browser(mtm);
    browser.open_typed(&format!("{SITE}/camera"));
    wait_until("the camera page", || title(&browser).starts_with("camera:"));
    assert_eq!(title(&browser), "camera:denied");

    // The page asks where the Mac is. WebKit gives it no answer at all.
    browser.open_typed(&format!("{SITE}/location"));
    wait_until("the location page", || {
        address(&browser).ends_with("/location")
    });
    pump(2.0);
    assert_eq!(browser.screen(), Screen::Page);
    assert_ne!(title(&browser), "location:granted");
}

fn full_screen_is_off(mtm: MainThreadMarker) {
    let browser = browser(mtm);
    browser.open_typed(&format!("{SITE}/fullscreen"));
    wait_until("the full screen page", || {
        title(&browser).starts_with("fullscreen:")
    });
    assert_eq!(title(&browser), "fullscreen:off");
}

fn downloads_save_nothing(mtm: MainThreadMarker) {
    let browser = fresh(mtm);
    browser.open_typed(&format!("{SITE}/download"));
    wait_until("the download to be refused", || idle(&browser));
    // Back on the page that was there before, with nothing saved.
    assert_eq!(browser.screen(), Screen::Page);
    assert_eq!(title(&browser), "ok");
    assert_eq!(browser.shown_status(), "Refused a download.");
}

/// Kills the process that draws the page, and waits for the crash screen.
fn crash(browser: &Browser) {
    let web_view = browser.web_view();
    // WebKit has no public way to find the page's process, and the test needs
    // one to kill it.
    assert!(web_view.respondsToSelector(sel!(_webProcessIdentifier)));
    // SAFETY: the method exists, as checked above, and returns a pid_t.
    let pid: i32 = unsafe { msg_send![web_view, _webProcessIdentifier] };
    assert!(pid > 1);
    let killed = std::process::Command::new("/bin/kill")
        .args(["-9", &pid.to_string()])
        .status();
    assert!(killed.is_ok_and(|status| status.success()));

    wait_until("the crash screen", || {
        browser.screen() == Screen::Refused(Problem::Crashed)
    });
}

fn a_crashed_page_stays_down(mtm: MainThreadMarker) {
    let browser = fresh(mtm);
    crash(&browser);
    // Nothing brings the page back unasked.
    pump(2.0);
    assert_eq!(browser.screen(), Screen::Refused(Problem::Crashed));
    assert_eq!(browser.shown_host(), "127.0.0.1");
}

/// A load that is asked for and then given up must not lend its name to the
/// page that stays on show, neither while that page is up nor when it falls
/// over. A page could otherwise sit, or crash, under the name of a site the
/// user trusts. WebKit goes on reporting the address that was asked for, most
/// stubbornly when Stop comes before the load has started.
fn an_abandoned_load_names_nothing(mtm: MainThreadMarker) {
    let stop = |browser: &Browser| {
        // SAFETY: `stopLoading:` is one of the browser's actions; its sender may be nil.
        let _: () = unsafe { msg_send![browser, stopLoading: None::<&AnyObject>] };
    };

    // With no page open, stopping leads back to the start screen.
    let browser = browser(mtm);
    browser.open_typed("example.org");
    stop(&browser);
    assert_eq!(browser.screen(), Screen::Start);
    assert_eq!(browser.shown_host(), "No site open");

    let browser = fresh(mtm);
    browser.open_typed("example.org");
    assert_eq!(browser.shown_host(), "example.org");
    stop(&browser);
    pump(0.5);
    assert_eq!(browser.screen(), Screen::Page);
    assert_eq!(title(&browser), "ok");
    assert_eq!(browser.shown_host(), "127.0.0.1");
    wait_until("the address bar to return to the page", || {
        browser.shown_address() == format!("{SITE}/ok")
    });

    // The crash screen says whose page fell over, and Reload brings that
    // page back.
    crash(&browser);
    assert_eq!(browser.shown_host(), "127.0.0.1");
}

/// The test site's `/trap` page starts a load of its own a hundred times a
/// second. Each one used to cancel the address the user had just typed, so
/// the user could never leave.
fn a_page_cannot_cancel_a_typed_address(mtm: MainThreadMarker) {
    let browser = browser(mtm);
    visit(&browser, "/trap", "trap");
    pump(0.3);

    browser.open_typed("example.org");
    wait_until("the typed address to open", || {
        browser.screen() == Screen::Page && title(&browser) == "Example Domain"
    });
    assert_eq!(browser.shown_host(), "example.org");
    assert_eq!(address(&browser), "https://example.org/");
}

/// A page on a public site asks for pictures from this Mac, which is how
/// pages look for the services running on it. None of the requests may
/// arrive. Needs the network.
fn pages_cannot_reach_local_addresses(mtm: MainThreadMarker) {
    let browser = browser(mtm);
    browser.open_typed("example.org");
    wait_until("example.org", || {
        browser.screen() == Screen::Page && title(&browser) == "Example Domain"
    });
    REACHED.lock().unwrap().clear();
    run_script(
        &browser,
        "new Image().src = 'http://127.0.0.1:8377/reached/by-number';\
         new Image().src = 'http://localhost:8377/reached/by-name';\
         document.body.style.backgroundImage = 'url(http://127.0.0.1:8377/reached/by-style)';\
         document.title = 'asked'",
    );
    wait_until("the page to ask", || title(&browser) == "asked");
    pump(2.0);
    let reached = REACHED.lock().unwrap().clone();
    assert!(
        reached.is_empty(),
        "a public page reached this Mac: {reached:?}"
    );

    // The other ways of writing an address on this Mac. The test site's own
    // pages are not encrypted, so nothing but the rule under test stands
    // between them and these.
    let browser = fresh(mtm);
    REACHED.lock().unwrap().clear();
    run_script(
        &browser,
        "['127.0.0.1', '0x7f.1', '2130706433', '[::1]', 'localhost', 'localhost.',\
          'www.localhost', 'joe@127.0.0.1', 'joe:secret@localhost']\
         .forEach(function (host, n) { new Image().src = 'http://' + host + ':8377/reached/' + n });\
         document.title = 'asked'",
    );
    wait_until("the page to ask", || title(&browser) == "asked");
    pump(2.0);
    let reached = REACHED.lock().unwrap().clone();
    assert!(reached.is_empty(), "a page reached this Mac: {reached:?}");
}

fn bad_certificates_are_final(mtm: MainThreadMarker) {
    for host in [
        "expired.badssl.com",
        "self-signed.badssl.com",
        "wrong.host.badssl.com",
        "untrusted-root.badssl.com",
    ] {
        let browser = browser(mtm);
        browser.open_typed(host);
        wait_until(host, || browser.screen() != Screen::Loading);
        assert_eq!(
            browser.screen(),
            Screen::Refused(Problem::BadCertificate),
            "{host}"
        );
        assert_eq!(browser.shown_host(), host);
        assert!(title(&browser).is_empty(), "{host}");
    }
}

/// WebKit loads a page from the list of dangerous sites all the same, and lays
/// a warning of its own over it that offers a way through. The app covers
/// both with its refusal, and nothing but leaving takes the refusal away.
fn dangerous_sites_are_refused(mtm: MainThreadMarker) {
    let refused = Screen::Refused(Problem::Dangerous);
    let press = |browser: &Browser, button: &str| {
        // SAFETY: each is one of the browser's actions; its sender may be nil.
        unsafe {
            let nobody = None::<&AnyObject>;
            let _: () = match button {
                "back" => msg_send![browser, goBack: nobody],
                "forward" => msg_send![browser, goForward: nobody],
                "reload" => msg_send![browser, reloadPage: nobody],
                _ => msg_send![browser, stopLoading: nobody],
            };
        }
    };

    // Opened first, with no page to go back to.
    for page in LISTED_PAGES {
        let browser = browser(mtm);
        browser.open_typed(&format!("{LISTED_HOST}{page}"));
        wait_until(page, || browser.screen() == refused);
        assert_eq!(browser.shown_host(), LISTED_HOST, "{page}");
        assert!(browser.shown_status().starts_with("Refused."), "{page}");
        for button in ["reload", "stop", "forward"] {
            press(&browser, button);
            pump(1.0);
            assert_eq!(browser.screen(), refused, "{page} after {button}");
        }
        press(&browser, "back");
        assert_eq!(browser.screen(), Screen::Start, "{page}");
        // The page is still there, under WebKit's warning and the start
        // screen. It never comes on show.
        pump(2.0);
        assert_eq!(browser.screen(), Screen::Start, "{page}");
        press(&browser, "stop");
        press(&browser, "forward");
        pump(1.0);
        assert_ne!(browser.screen(), Screen::Page, "{page}");
    }

    // Opened from another page: going back shows that page again, and going
    // forward is refused like the first time.
    let browser = fresh(mtm);
    browser.open_typed(&format!("{LISTED_HOST}{}", LISTED_PAGES[0]));
    wait_until("the refusal", || browser.screen() == refused);
    for _ in 0..2 {
        press(&browser, "back");
        wait_until("the page before", || {
            browser.screen() == Screen::Page && title(&browser) == "ok"
        });
        assert!(!has_warning(browser.web_view()));
        assert_eq!(browser.shown_host(), "127.0.0.1");
        press(&browser, "forward");
        wait_until("the refusal again", || browser.screen() == refused);
        assert_eq!(browser.shown_host(), LISTED_HOST);
    }
}

/// Starts the test site. Each connection gets its own thread, because WebKit
/// opens spare ones and may leave them silent.
fn serve() {
    // The second address is this Mac again, as IPv6 writes it.
    for address in ["127.0.0.1:8377", "[::1]:8377"] {
        let listener = TcpListener::bind(address).expect("port 8377 is free");
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                std::thread::spawn(move || {
                    let mut line = String::new();
                    if BufReader::new(&stream).read_line(&mut line).is_ok() {
                        let path = line.split(' ').nth(1).unwrap_or("/");
                        if path.starts_with("/reached/") {
                            REACHED.lock().unwrap().push(path.to_owned());
                        }
                        if path == "/held" {
                            hold_back(&stream);
                            return;
                        }
                        let _ = (&stream).write_all(respond(path).as_bytes());
                    }
                });
            }
        });
    }
}

/// Sends the start of a page, enough for it to arrive, and the part that can
/// be drawn only once `HELD` is cleared.
fn hold_back(mut stream: &TcpStream) {
    let head = "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nConnection: close\r\n\r\n\
                <title>held</title>";
    if stream.write_all(head.as_bytes()).is_err() {
        return;
    }
    let started = Instant::now();
    while HELD.load(Ordering::Relaxed) && started.elapsed() < Duration::from_secs(30) {
        std::thread::sleep(Duration::from_millis(10));
    }
    let _ = stream.write_all(b"<body>held</body>");
}

fn respond(path: &str) -> String {
    let target = |kind: &str| match kind {
        "file" => "file:///etc/passwd",
        "data" => "data:text/html,<title>bad</title>",
        "javascript" => "javascript:document.title='bad'",
        "lan" => "https://192.168.1.1/",
        "router" => "http://router/",
        "local" => "https://printer.local/",
        "loopback" => "http://127.0.0.1:8378/",
        "login" => "https://bank.example@example.org/",
        _ => "about:blank",
    };
    let page = |body: &str| {
        format!(
            "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\n\
             Connection: close\r\n\r\n{body}",
            body.len()
        )
    };
    if let Some(kind) = path.strip_prefix("/redirect/") {
        let to = target(kind);
        return format!(
            "HTTP/1.1 302 Found\r\nLocation: {to}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
        );
    }
    if let Some(kind) = path.strip_prefix("/script/") {
        let to = target(kind);
        return page(&format!(
            "<title>script</title><script>location.href = \"{to}\"</script>"
        ));
    }
    match path {
        "/ok" => page("<title>ok</title>ok"),
        "/again" => page("<title>again</title>again"),
        "/trap" => page(
            "<title>trap</title><script>setInterval(function () { location.href = '/nothing' }, 10)</script>",
        ),
        // Nothing to show, so the page that asked stays where it is.
        "/nothing" => "HTTP/1.1 204 No Content\r\nConnection: close\r\n\r\n".to_owned(),
        "/link" => page("<title>link</title><script>location.href = '/again'</script>"),
        "/rewrite" => page(
            "<script>history.pushState({}, '', '/page-1'); document.title = 'rewritten'</script>",
        ),
        "/frames" => page(
            "<title>frames:0</title>\
             <script>var n = 0; onmessage = function () { document.title = 'frames:' + ++n }</script>\
             <iframe src=\"data:text/html,<script>parent.postMessage(1,'*')</script>\"></iframe>\
             <iframe src=\"http://127.0.0.1:8378/\"></iframe>",
        ),
        "/popup" => page(
            "<script>var w = window.open('/ok');\
             document.title = 'popup:' + (w ? 'opened' : 'blocked')</script>",
        ),
        "/dialogs" => page(
            "<script>alert('one'); var c = confirm('two'); var p = prompt('three');\
             document.title = 'dialogs:' + c + ':' + p</script>",
        ),
        "/camera" => page(
            "<script>var deny = function () { document.title = 'camera:denied' };\
             if (!navigator.mediaDevices) deny(); else\
             navigator.mediaDevices.getUserMedia({ video: true, audio: true })\
             .then(function () { document.title = 'camera:granted' }, deny)</script>",
        ),
        "/location" => page(
            "<script>navigator.geolocation.getCurrentPosition(\
             function () { document.title = 'location:granted' },\
             function () { document.title = 'location:denied' })</script>",
        ),
        "/fullscreen" => page(
            "<script>var on = document.fullscreenEnabled || document.webkitFullscreenEnabled;\
             document.title = 'fullscreen:' + (on ? 'on' : 'off')</script>",
        ),
        "/download" => "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\n\
                        Content-Disposition: attachment; filename=\"bad.dmg\"\r\n\
                        Content-Length: 3\r\nConnection: close\r\n\r\nbad"
            .to_owned(),
        _ => "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_owned(),
    }
}
