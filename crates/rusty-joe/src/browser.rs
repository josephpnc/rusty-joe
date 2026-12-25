//! The browser itself: it owns the web view and the window's contents, answers
//! the buttons and menus, and decides what WebKit may do. Every refusal ends
//! here, either silently or as a screen the app draws.

use std::cell::RefCell;
use std::ptr::NonNull;

use address_policy::{Address, Refusal};
use block2::DynBlock;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{NSControl, NSView, NSWorkspace};
use objc2_foundation::{NSError, NSObject, NSObjectProtocol, NSRect, NSString, NSTimer};
use objc2_web_kit::{
    WKFrameInfo, WKMediaCaptureType, WKNavigation, WKNavigationAction, WKNavigationActionPolicy,
    WKNavigationDelegate, WKNavigationResponse, WKNavigationResponsePolicy, WKNavigationType,
    WKPermissionDecision, WKSecurityOrigin, WKUIDelegate, WKWebView, WKWebpagePreferences,
    WKWebpagePreferencesUpgradeToHTTPSPolicy,
};

use crate::navigation::{self, Decision, Target};
use crate::ui::{Chrome, Plate};
use crate::{freshness, hardening, page_view, paint};

/// Why the refusal screen is up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Problem {
    /// The site was asked for as `http:` and has no working https.
    NotEncrypted,
    /// Expired, self-signed, for another site, or otherwise not to be trusted.
    /// WebKit reports all of these alike.
    BadCertificate,
    /// Words, or anything else typed that is not an address.
    NotAnAddress,
    /// A file, script, app link or the like.
    WrongKind,
    /// A name or password inside the address.
    ContainsLogin,
    /// A page tried to send the user somewhere the policy refuses.
    BlockedLink,
    Unreachable,
    /// The process drawing the page died. It is never restarted unasked.
    Crashed,
    /// The page, or something inside it, is on the system's list of sites
    /// reported for phishing or malware. WebKit loads such a page all the
    /// same and lays a warning of its own over it, with a way through. The
    /// app covers both.
    Dangerous,
}

/// What fills the page area.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Screen {
    Start,
    Loading,
    Page,
    Refused(Problem),
}

/// Turns the error WebKit reports for a page that never arrived into a
/// problem to show. `None` means the load was only cancelled.
pub fn problem_for_failure(code: isize, was_http: bool) -> Option<Problem> {
    match code {
        // Cancelled by the user or the app, or cut short by a refusal.
        -999 | 102 => None,
        -1206..=-1201 => Some(Problem::BadCertificate),
        _ if was_http => Some(Problem::NotEncrypted),
        // The secure connection failed before any certificate could be judged.
        -1200 => Some(Problem::BadCertificate),
        _ => Some(Problem::Unreachable),
    }
}

struct Copy {
    title: &'static str,
    body: String,
    note: &'static str,
    connection: &'static str,
    status: &'static str,
}

impl Problem {
    fn from_typed(refusal: &Refusal) -> Option<Self> {
        match refusal {
            Refusal::Empty => None,
            Refusal::NotAnAddress => Some(Problem::NotAnAddress),
            Refusal::WrongKind => Some(Problem::WrongKind),
            Refusal::ContainsLogin => Some(Problem::ContainsLogin),
        }
    }

    fn from_page(refusal: &Refusal) -> Self {
        match refusal {
            Refusal::WrongKind => Problem::WrongKind,
            Refusal::ContainsLogin => Problem::ContainsLogin,
            Refusal::Empty | Refusal::NotAnAddress => Problem::BlockedLink,
        }
    }

    /// Whether the refusal is about a site, whose name then stays on show.
    fn names_a_site(self) -> bool {
        use Problem::*;
        matches!(
            self,
            NotEncrypted | BadCertificate | Unreachable | Crashed | Dangerous
        )
    }

    /// Whether Reload may ask for the site again. One reported as dangerous
    /// gets no second visit.
    fn can_retry(self) -> bool {
        self.names_a_site() && self != Problem::Dangerous
    }

    fn copy(self, host: &str) -> Copy {
        let nothing_loaded = "Refused. Nothing was loaded.";
        match self {
            Problem::NotEncrypted => Copy {
                title: "No lock, no entry",
                body: format!(
                    "{host} is not encrypted. Anyone on the network could read the page or \
                     change it on the way to you."
                ),
                note: "There is no “continue anyway” button. That is the feature.",
                connection: "Refused: not encrypted",
                status: nothing_loaded,
            },
            Problem::BadCertificate => Copy {
                title: "Bad ID at the door",
                body: format!(
                    "{host} showed a certificate that is expired, made for another site or not vouched for, so RustyJoe cannot tell who is really there."
                ),
                note: "There is no “continue anyway” button. The site owner has to fix this one.",
                connection: "Refused: certificate not trusted",
                status: nothing_loaded,
            },
            Problem::NotAnAddress => Copy {
                title: "That is not an address",
                body: "RustyJoe does not search the web. Type a full address, such as example.com."
                    .into(),
                note: "Nothing you typed was sent anywhere.",
                connection: "Refused: nothing was opened",
                status: "Refused. Nothing was sent.",
            },
            Problem::WrongKind => Copy {
                title: "Wrong kind of address",
                body: "RustyJoe opens HTTPS pages only. Files, scripts and app links stay shut."
                    .into(),
                note: "Nothing was opened.",
                connection: "Refused: not a web page",
                status: nothing_loaded,
            },
            Problem::ContainsLogin => Copy {
                title: "A login hides in that address",
                body: "A name or password in front of an @ can disguise where an address really \
                       goes, so RustyJoe does not open such addresses."
                    .into(),
                note: "Nothing was opened.",
                connection: "Refused: login in the address",
                status: nothing_loaded,
            },
            Problem::BlockedLink => Copy {
                title: "That door stays shut",
                body: "The page tried to send you to an address RustyJoe does not open, such as \
                       one on your own network."
                    .into(),
                note: "Nothing was opened.",
                connection: "Refused: not a public address",
                status: nothing_loaded,
            },
            Problem::Unreachable => Copy {
                title: "Nobody home",
                body: format!(
                    "RustyJoe could not reach {host}. The site may be down, the name may be \
                     wrong, or you may be offline."
                ),
                note: "Nothing was loaded.",
                connection: "Could not connect",
                status: "Nothing was loaded.",
            },
            Problem::Crashed => Copy {
                title: "The page fell over",
                body: format!(
                    "The process showing {host} stopped. RustyJoe will not start it again by \
                     itself."
                ),
                note: "Reload only if you trust the site.",
                connection: "Stopped: the page crashed",
                status: "The page crashed.",
            },
            Problem::Dangerous => Copy {
                title: "Known troublemaker",
                body: format!(
                    "{host}, or something inside the page, is on the list of sites reported \
                     for stealing passwords or spreading harmful software."
                ),
                note: "There is no “continue anyway” button. That is the feature.",
                connection: "Refused: reported as dangerous",
                status: "Refused. The page stays out of sight.",
            },
        }
    }
}

#[derive(Clone)]
struct State {
    screen: Screen,
    /// The site being loaded or refused. A page on show is asked for its own.
    host: String,
    /// The site of the page on show, once WebKit has committed to it.
    shown_host: Option<String>,
    /// Set while loading an address that was asked for as `http:`.
    http_host: Option<String>,
    /// The last address a load was started for, so a refusal can be retried.
    last: Option<Address>,
    /// A one-off line for the status bar, such as "Stopped."
    note: Option<&'static str>,
    zoom: f64,
}

pub struct Ivars {
    web_view: Retained<WKWebView>,
    chrome: Chrome,
    state: RefCell<State>,
    timer: RefCell<Option<Retained<NSTimer>>>,
}

define_class!(
    // SAFETY: NSObject has no subclassing requirements, and Browser has no Drop.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "RustyJoeBrowser"]
    #[ivars = Ivars]
    pub struct Browser;

    // SAFETY: each method takes the one object argument AppKit passes to an
    // action or a timer.
    impl Browser {
        #[unsafe(method(go:))]
        fn go(&self, _sender: Option<&AnyObject>) {
            let chrome = &self.ivars().chrome;
            let typed = chrome.address.stringValue().to_string();
            // Typing is over, so the bar may follow the page again.
            if let Some(window) = chrome.root.window() {
                window.makeFirstResponder(None);
            }
            self.open_typed(&typed);
        }

        #[unsafe(method(goBack:))]
        fn go_back(&self, _sender: Option<&AnyObject>) {
            match self.screen() {
                // Settling would only find the dangerous page again. The way
                // out is the page before it or, failing that, the start
                // screen, which covers it until another page is opened.
                Screen::Refused(Problem::Dangerous) => {
                    if !self.step_back() {
                        self.with(|state| state.screen = Screen::Start);
                        self.refresh();
                    }
                }
                Screen::Refused(_) => self.settle(),
                _ => {
                    self.step_back();
                }
            }
        }

        #[unsafe(method(goForward:))]
        fn go_forward(&self, _sender: Option<&AnyObject>) {
            if !matches!(self.screen(), Screen::Refused(_)) {
                // SAFETY: a plain call with no arguments.
                unsafe { self.ivars().web_view.goForward() };
            }
        }

        #[unsafe(method(reloadPage:))]
        fn reload_page(&self, _sender: Option<&AnyObject>) {
            let (screen, last) = self.with(|state| (state.screen, state.last.clone()));
            match (screen, last) {
                (Screen::Page | Screen::Refused(Problem::Crashed), _) => {
                    // A page on show stays there while it is fetched again.
                    self.with(|state| {
                        if state.screen != Screen::Page {
                            state.screen = Screen::Loading;
                        }
                    });
                    // SAFETY: a plain call with no arguments.
                    unsafe { self.ivars().web_view.reload() };
                    self.refresh();
                }
                (Screen::Refused(problem), Some(address)) if problem.can_retry() => {
                    self.load(&address);
                }
                _ => {}
            }
        }

        #[unsafe(method(stopLoading:))]
        fn stop_loading(&self, _sender: Option<&AnyObject>) {
            // SAFETY: a plain getter and a plain call, neither with arguments.
            let stopped = unsafe {
                let web_view = &self.ivars().web_view;
                let busy = self.screen() == Screen::Loading || web_view.isLoading();
                if busy {
                    web_view.stopLoading();
                }
                busy
            };
            if stopped {
                self.with(|state| state.note = Some("Stopped."));
                self.settle();
            }
        }

        #[unsafe(method(focusAddress:))]
        fn focus_address(&self, _sender: Option<&AnyObject>) {
            // SAFETY: selects the field's text; the sender may be nil.
            unsafe { self.ivars().chrome.address.selectText(None) };
        }

        #[unsafe(method(zoomIn:))]
        fn zoom_in(&self, _sender: Option<&AnyObject>) {
            self.zoom(|zoom| zoom * 1.1);
        }

        #[unsafe(method(zoomOut:))]
        fn zoom_out(&self, _sender: Option<&AnyObject>) {
            self.zoom(|zoom| zoom / 1.1);
        }

        #[unsafe(method(zoomToActualSize:))]
        fn zoom_to_actual_size(&self, _sender: Option<&AnyObject>) {
            self.zoom(|_| 1.0);
        }

        /// Runs a few times a second while a page is loading or on show.
        #[unsafe(method(tick:))]
        fn tick(&self, _timer: Option<&AnyObject>) {
            // WebKit may only find out that a page is on the list of dangerous
            // sites once the page is already on show.
            if self.screen() == Screen::Page && page_view::has_warning(&self.ivars().web_view) {
                self.show_page();
            }
            self.follow_address();
            let look = &self.ivars().chrome.look;
            if !look.loading.get() {
                return;
            }
            // SAFETY: a plain getter with no arguments.
            look.progress.set(unsafe { self.ivars().web_view.estimatedProgress() });
            if !NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion() {
                look.steam.set(look.steam.get() + 1);
            }
            self.ivars().chrome.root.setNeedsDisplay(true);
            self.ivars().chrome.loading.setNeedsDisplay(true);
        }
    }

    // SAFETY: NSObjectProtocol has no safety requirements.
    unsafe impl NSObjectProtocol for Browser {}

    // SAFETY: each method below matches the signature WebKit declares.
    unsafe impl WKNavigationDelegate for Browser {
        #[unsafe(method(webView:decidePolicyForNavigationAction:preferences:decisionHandler:))]
        fn decide_policy_for_navigation_action(
            &self,
            _web_view: &WKWebView,
            action: &WKNavigationAction,
            preferences: &WKWebpagePreferences,
            decision_handler: &DynBlock<
                dyn Fn(WKNavigationActionPolicy, NonNull<WKWebpagePreferences>),
            >,
        ) {
            // SAFETY: plain getters with no arguments.
            let (frame, url, kind, download) = unsafe {
                let frame = action.targetFrame().map(|frame| frame.isMainFrame());
                let url = action.request().URL().and_then(|url| url.absoluteString());
                (frame, url, action.navigationType(), action.shouldPerformDownload())
            };
            let target = match frame {
                Some(true) => Target::Page,
                Some(false) => Target::Frame,
                None => Target::NewWindow { clicked: kind == WKNavigationType::LinkActivated },
            };
            let url = url.map(|url| url.to_string()).unwrap_or_default();
            // A link marked "download" is not a page, whatever its address.
            let decision = if download { Decision::Ignore } else { navigation::decide(&url, target) };

            let policy = match decision {
                Decision::Allow => WKNavigationActionPolicy::Allow,
                _ => WKNavigationActionPolicy::Cancel,
            };
            // The preferences are this page load's own copy of the hardened
            // ones, and go back as they came. The one exception exists only in
            // test builds: WebKit's "https or nothing" rule would stop the test
            // site, which has no https to offer.
            if address_policy::is_test_origin(&url) {
                // SAFETY: a plain setter, given one of the values WebKit declares.
                unsafe {
                    preferences.setPreferredHTTPSNavigationPolicy(
                        WKWebpagePreferencesUpgradeToHTTPSPolicy::KeepAsRequested,
                    );
                }
            }
            // WebKit requires exactly one call, which every path above reaches.
            decision_handler.call((policy, NonNull::from(preferences)));
            match decision {
                Decision::Allow => {}
                Decision::Open(address) => self.load(&address),
                Decision::Refuse(refusal) => self.refuse(Problem::from_page(&refusal)),
                Decision::Ignore if download => self.note("Refused a download."),
                Decision::Ignore if target != Target::Frame => self.note("Refused a pop-up."),
                Decision::Ignore => {}
            }
        }

        /// Anything WebKit cannot show as a page would be a download.
        #[unsafe(method(webView:decidePolicyForNavigationResponse:decisionHandler:))]
        fn decide_policy_for_navigation_response(
            &self,
            _web_view: &WKWebView,
            response: &WKNavigationResponse,
            decision_handler: &DynBlock<dyn Fn(WKNavigationResponsePolicy)>,
        ) {
            // SAFETY: a plain getter with no arguments.
            if unsafe { response.canShowMIMEType() } {
                decision_handler.call((WKNavigationResponsePolicy::Allow,));
            } else {
                decision_handler.call((WKNavigationResponsePolicy::Cancel,));
                self.note("Refused a download.");
            }
        }

        #[unsafe(method(webView:didStartProvisionalNavigation:))]
        fn did_start(&self, _web_view: &WKWebView, _navigation: Option<&WKNavigation>) {
            self.started();
        }

        #[unsafe(method(webView:didReceiveServerRedirectForProvisionalNavigation:))]
        fn did_redirect(&self, _web_view: &WKWebView, _navigation: Option<&WKNavigation>) {
            self.started();
        }

        #[unsafe(method(webView:didCommitNavigation:))]
        fn did_commit(&self, _web_view: &WKWebView, _navigation: Option<&WKNavigation>) {
            let address = self.page_address();
            self.with(|state| {
                state.shown_host = address.as_ref().map(|address| address.host().to_owned());
                state.http_host = None;
                state.note = None;
            });
            if let Some(address) = address {
                let text = NSString::from_str(address.as_str());
                self.ivars().chrome.address.setStringValue(&text);
            }
            self.show_page();
        }

        #[unsafe(method(webView:didFinishNavigation:))]
        fn did_finish(&self, _web_view: &WKWebView, _navigation: Option<&WKNavigation>) {
            self.refresh();
        }

        #[unsafe(method(webView:didFailProvisionalNavigation:withError:))]
        fn did_fail_to_start(
            &self,
            _web_view: &WKWebView,
            _navigation: Option<&WKNavigation>,
            error: &NSError,
        ) {
            let was_http = self.with(|state| state.http_host.as_deref() == Some(&*state.host));
            match problem_for_failure(error.code(), was_http) {
                Some(problem) => self.refuse(problem),
                None if self.screen() == Screen::Loading => self.settle(),
                None => {}
            }
        }

        #[unsafe(method(webView:didFailNavigation:withError:))]
        fn did_fail(&self, _web_view: &WKWebView, _navigation: Option<&WKNavigation>, _error: &NSError) {
            self.refresh();
        }

        #[unsafe(method(webViewWebContentProcessDidTerminate:))]
        fn process_did_terminate(&self, _web_view: &WKWebView) {
            self.refuse(Problem::Crashed);
        }
    }

    // SAFETY: the method below matches the signature WebKit declares.
    unsafe impl WKUIDelegate for Browser {
        /// Camera and microphone: always no. The other methods of this
        /// protocol are left out on purpose, which makes WebKit do nothing
        /// for page dialogs, new windows and file choosers.
        #[unsafe(method(webView:requestMediaCapturePermissionForOrigin:initiatedByFrame:type:decisionHandler:))]
        fn request_media_capture(
            &self,
            _web_view: &WKWebView,
            _origin: &WKSecurityOrigin,
            _frame: &WKFrameInfo,
            _kind: WKMediaCaptureType,
            decision_handler: &DynBlock<dyn Fn(WKPermissionDecision)>,
        ) {
            decision_handler.call((WKPermissionDecision::Deny,));
        }
    }
);

impl State {
    /// What to show while a page from `host` is on its way. A page already on
    /// show stays if it is from the same site: nothing could then sit under
    /// the wrong domain. Any other load gets the loading screen, which covers
    /// the old page until the new one has arrived.
    fn while_loading(&self, host: &str) -> Screen {
        if self.screen == Screen::Page && self.shown_host.as_deref() == Some(host) {
            Screen::Page
        } else {
            Screen::Loading
        }
    }
}

impl Browser {
    /// Builds the browser, or says which security setting is missing. The
    /// caller must keep the result alive: the views only point back at it.
    pub fn new(mtm: MainThreadMarker, frame: NSRect) -> Result<Retained<Self>, &'static str> {
        let web_view = hardening::web_view(mtm, frame)?;
        let chrome = Chrome::new(mtm, &web_view, &freshness::current());
        let state = State {
            screen: Screen::Start,
            host: String::new(),
            shown_host: None,
            http_host: None,
            last: None,
            note: None,
            zoom: 1.0,
        };
        let ivars = Ivars {
            web_view,
            chrome,
            state: RefCell::new(state),
            timer: RefCell::new(None),
        };
        let this = Self::alloc(mtm).set_ivars(ivars);
        // SAFETY: NSObject's plain `init`.
        let this: Retained<Self> = unsafe { msg_send![super(this), init] };

        let (web_view, chrome) = (&this.ivars().web_view, &this.ivars().chrome);
        let navigation: &ProtocolObject<dyn WKNavigationDelegate> =
            ProtocolObject::from_ref(&*this);
        let ui: &ProtocolObject<dyn WKUIDelegate> = ProtocolObject::from_ref(&*this);
        // SAFETY: valid objects. Every one of these references is weak, and
        // the caller keeps the browser alive.
        unsafe {
            web_view.setNavigationDelegate(Some(navigation));
            web_view.setUIDelegate(Some(ui));
            let actions: [(&NSControl, _); 7] = [
                (&chrome.back, sel!(goBack:)),
                (&chrome.forward, sel!(goForward:)),
                (&chrome.reload, sel!(reloadPage:)),
                (&chrome.stop, sel!(stopLoading:)),
                (&chrome.go, sel!(go:)),
                (&chrome.address, sel!(go:)),
                (&chrome.leave, sel!(goBack:)),
            ];
            for (control, action) in actions {
                control.setTarget(Some(&this));
                control.setAction(Some(action));
            }
        }
        chrome.root.setFrame(frame);
        this.refresh();
        Ok(this)
    }

    /// The view to put in the window.
    pub fn view(&self) -> &NSView {
        &self.ivars().chrome.root
    }

    pub fn web_view(&self) -> &WKWebView {
        &self.ivars().web_view
    }

    pub fn screen(&self) -> Screen {
        self.with(|state| state.screen)
    }

    /// The domain on show beside the lock.
    pub fn shown_host(&self) -> String {
        self.ivars().chrome.host.stringValue().to_string()
    }

    /// The text in the address bar.
    pub fn shown_address(&self) -> String {
        self.ivars().chrome.address.stringValue().to_string()
    }

    /// The line in the status bar.
    pub fn shown_status(&self) -> String {
        self.ivars().chrome.status.stringValue().to_string()
    }

    /// Opens what the user typed, or shows why not.
    pub fn open_typed(&self, text: &str) {
        match Address::from_typed(text) {
            Ok(address) => self.load(&address),
            Err(refusal) => {
                if let Some(problem) = Problem::from_typed(&refusal) {
                    self.refuse(problem);
                }
            }
        }
    }

    fn with<T>(&self, change: impl FnOnce(&mut State) -> T) -> T {
        change(&mut self.ivars().state.borrow_mut())
    }

    fn load(&self, address: &Address) {
        self.with(|state| {
            state.screen = state.while_loading(address.host());
            state.host = address.host().to_owned();
            state.http_host = address.was_http().then(|| address.host().to_owned());
            state.last = Some(address.clone());
            state.note = None;
        });
        self.ivars()
            .chrome
            .address
            .setStringValue(&NSString::from_str(address.as_str()));
        self.refresh();
        navigation::open(&self.ivars().web_view, address);
    }

    /// WebKit has started on a page, or been redirected to another.
    fn started(&self) {
        let address = self.page_address();
        self.with(|state| {
            state.note = None;
            let Some(address) = address else {
                state.screen = Screen::Loading;
                return;
            };
            state.screen = state.while_loading(address.host());
            if state.http_host.as_deref() != Some(address.host()) {
                state.http_host = None;
            }
            state.host = address.host().to_owned();
            state.last = Some(address);
        });
        self.refresh();
    }

    fn refuse(&self, problem: Problem) {
        self.with(|state| {
            state.screen = Screen::Refused(problem);
            state.note = None;
        });
        self.refresh();
    }

    fn note(&self, note: &'static str) {
        self.with(|state| state.note = Some(note));
        self.refresh();
    }

    /// Back to whatever is really there: the page, or the start screen.
    fn settle(&self) {
        // SAFETY: a plain getter with no arguments.
        if unsafe { self.ivars().web_view.URL() }.is_some() {
            self.show_page();
        } else {
            self.with(|state| state.screen = Screen::Start);
            self.refresh();
        }
    }

    /// Puts the page WebKit holds on show, or a refusal in its place if WebKit
    /// has laid its warning over it. No page comes on show any other way, so
    /// neither the dangerous page nor WebKit's way through to it can be seen
    /// or clicked.
    fn show_page(&self) {
        let dangerous = page_view::has_warning(&self.ivars().web_view);
        let host = self.page_address().map(|address| address.host().to_owned());
        self.with(|state| {
            if !dangerous {
                state.screen = Screen::Page;
                return;
            }
            state.screen = Screen::Refused(Problem::Dangerous);
            state.note = None;
            if let Some(host) = host {
                state.host = host;
            }
        });
        self.refresh();
    }

    /// Goes to the page before this one and says whether there was one.
    /// WebKit's own `goBack` will not do: while its warning is up, it loads
    /// the page under the warning again instead.
    fn step_back(&self) -> bool {
        let web_view = &self.ivars().web_view;
        // SAFETY: plain getters with no arguments, then a call that is given
        // an item from this web view's own list.
        unsafe {
            let Some(item) = web_view.backForwardList().backItem() else {
                return false;
            };
            web_view.goToBackForwardListItem(&item);
        }
        true
    }

    fn zoom(&self, change: impl FnOnce(f64) -> f64) {
        let zoom = self.with(|state| {
            state.zoom = change(state.zoom).clamp(0.5, 3.0);
            state.zoom
        });
        // SAFETY: a setter that takes a number, kept within sensible limits.
        unsafe { self.ivars().web_view.setPageZoom(zoom) };
    }

    /// The address WebKit is showing or loading, if the policy accepts it. The
    /// domain on show always comes from here, never from what was typed.
    fn page_address(&self) -> Option<Address> {
        // SAFETY: a plain getter with no arguments.
        let url = unsafe { self.ivars().web_view.URL() }?.absoluteString()?;
        Address::from_page(&url.to_string()).ok()
    }

    /// Brings every view in line with the state.
    fn refresh(&self) {
        let (web_view, chrome) = (&self.ivars().web_view, &self.ivars().chrome);
        let state = self.with(|state| state.clone());
        // SAFETY: plain getters with no arguments.
        let (can_go_back, can_go_forward, still_loading) = unsafe {
            (
                web_view.canGoBack(),
                web_view.canGoForward(),
                web_view.isLoading(),
            )
        };

        let nothing_open = "No site open".to_owned();
        let (host, connection, status, plate) = match state.screen {
            Screen::Start => (
                nothing_open,
                "Type an address below",
                "Ready.".to_owned(),
                Plate::Quiet,
            ),
            Screen::Loading => {
                let status = format!("Brewing {}", state.host);
                (
                    state.host.clone(),
                    "Connecting and checking the certificate",
                    status,
                    Plate::Quiet,
                )
            }
            Screen::Page => match self.page_address() {
                Some(address) if address.as_str().starts_with("https://") => {
                    let host = address.host().to_owned();
                    (
                        host,
                        "HTTPS, certificate checked",
                        "Done.".to_owned(),
                        Plate::Safe,
                    )
                }
                Some(address) => {
                    let host = address.host().to_owned();
                    (
                        host,
                        "Test site, not encrypted",
                        "Done.".to_owned(),
                        Plate::Quiet,
                    )
                }
                None => (
                    "Unknown site".to_owned(),
                    "Not checked",
                    String::new(),
                    Plate::Bad,
                ),
            },
            Screen::Refused(problem) => {
                let copy = problem.copy(&state.host);
                chrome
                    .refusal_title
                    .setStringValue(&NSString::from_str(copy.title));
                chrome
                    .refusal_body
                    .setStringValue(&NSString::from_str(&copy.body));
                chrome
                    .refusal_note
                    .setStringValue(&NSString::from_str(copy.note));
                chrome.refusal.arrange();
                let host = match problem {
                    Problem::NotAnAddress => "Not an address".to_owned(),
                    problem if problem.names_a_site() => state.host.clone(),
                    _ => nothing_open,
                };
                (host, copy.connection, copy.status.to_owned(), Plate::Bad)
            }
        };
        let status = match state.note {
            Some(note) => note.to_owned(),
            None if state.screen == Screen::Page && still_loading => format!("Brewing {host}"),
            None => status,
        };
        chrome.host.setStringValue(&NSString::from_str(&host));
        chrome
            .connection
            .setStringValue(&NSString::from_str(connection));
        chrome.status.setStringValue(&NSString::from_str(&status));
        let ink = match plate {
            Plate::Quiet => 0xD8CFC5,
            Plate::Safe => 0x9AD0BE,
            Plate::Bad => 0xF2A79B,
        };
        chrome.connection.setTextColor(Some(&paint::color(ink)));

        let loading = state.screen == Screen::Loading;
        let refused = matches!(state.screen, Screen::Refused(_));
        chrome.start.setHidden(state.screen != Screen::Start);
        chrome.loading.setHidden(!loading);
        chrome.refusal.setHidden(!refused);
        // The page is never hidden, only covered: the three screens above sit
        // on top of it and take its clicks. Some sites reload themselves when
        // they find they were loaded out of sight, which hiding the page during
        // every load turned into an endless loop. What a covered page must not
        // keep is the keyboard.
        if state.screen != Screen::Page
            && let Some(window) = chrome.root.window()
            && let Some(focused) = window.firstResponder()
            && let Ok(focused) = focused.downcast::<NSView>()
            && focused.isDescendantOf(web_view)
        {
            window.makeFirstResponder(None);
        }

        chrome.back.setEnabled(refused || can_go_back);
        chrome.forward.setEnabled(!refused && can_go_forward);
        // A page on show may still be fetching: its own pictures and scripts,
        // or the next page from the same site.
        let busy = loading || state.screen == Screen::Page && still_loading;
        chrome.stop.setEnabled(busy);
        chrome.reload.setEnabled(match state.screen {
            Screen::Page => true,
            Screen::Refused(problem) => problem.can_retry(),
            Screen::Start | Screen::Loading => false,
        });

        chrome.look.plate.set(plate);
        chrome.look.loading.set(busy);
        if !busy {
            chrome.look.progress.set(0.0);
        }
        self.run_timer(busy || state.screen == Screen::Page);
        chrome.root.setNeedsDisplay(true);
    }

    /// A page can change its own address without loading anything, and WebKit
    /// does not say when. So while a page is on show, the bar is compared with
    /// the page's real address a few times a second. It is left alone while
    /// the user is typing in it.
    fn follow_address(&self) {
        let address = &self.ivars().chrome.address;
        if self.screen() != Screen::Page || address.currentEditor().is_some() {
            return;
        }
        if let Some(page) = self.page_address()
            && address.stringValue().to_string() != page.as_str()
        {
            address.setStringValue(&NSString::from_str(page.as_str()));
        }
    }

    /// The timer runs while a page is loading, to move the progress bar and
    /// the steam, and while one is on show, to keep the address bar true.
    fn run_timer(&self, wanted: bool) {
        let mut timer = self.ivars().timer.borrow_mut();
        if wanted && timer.is_none() {
            // SAFETY: `tick:` is a method of this class that takes the timer.
            // The timer keeps the browser alive until it is stopped below.
            *timer = Some(unsafe {
                NSTimer::scheduledTimerWithTimeInterval_target_selector_userInfo_repeats(
                    0.26,
                    self,
                    sel!(tick:),
                    None,
                    true,
                )
            });
        } else if !wanted && let Some(timer) = timer.take() {
            timer.invalidate();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn failures_are_explained() {
        use Problem::*;
        // Cancelled loads are not problems.
        assert_eq!(problem_for_failure(-999, false), None);
        assert_eq!(problem_for_failure(102, true), None);
        // Certificate errors are final, even for a site first asked for as http.
        for code in -1206..=-1201 {
            assert_eq!(problem_for_failure(code, true), Some(BadCertificate));
        }
        assert_eq!(problem_for_failure(-1200, false), Some(BadCertificate));
        // An upgraded address that will not connect has no encryption to offer.
        assert_eq!(problem_for_failure(-1200, true), Some(NotEncrypted));
        assert_eq!(problem_for_failure(-1004, true), Some(NotEncrypted));
        assert_eq!(problem_for_failure(-1004, false), Some(Unreachable));
        assert_eq!(problem_for_failure(-1003, false), Some(Unreachable));
    }
}
