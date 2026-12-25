//! RustyJoe: a small browser with a short memory.
//!
//! This is the app shell: the window, the menus and their keyboard shortcuts.
//! Everything else lives in the library beside it.

use address_policy::ALLOWS_TEST_ORIGIN;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject, Sel};
use objc2::{MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{
    NSApplication, NSApplicationActivationPolicy, NSApplicationDelegate, NSBackingStoreType,
    NSMenu, NSMenuItem, NSWindow, NSWindowStyleMask, NSWindowTitleVisibility,
};
use objc2_foundation::{NSObject, NSObjectProtocol, NSPoint, NSRect, NSSize, NSString, ns_string};
use rusty_joe::browser::Browser;

define_class!(
    // SAFETY: NSObject has no subclassing requirements, and AppDelegate has no Drop.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "RustyJoeAppDelegate"]
    struct AppDelegate;

    // SAFETY: NSObjectProtocol has no safety requirements.
    unsafe impl NSObjectProtocol for AppDelegate {}

    // SAFETY: the method below matches the signature AppKit declares.
    unsafe impl NSApplicationDelegate for AppDelegate {
        /// Closing the window ends the session, so it also quits the app.
        #[unsafe(method(applicationShouldTerminateAfterLastWindowClosed:))]
        fn should_terminate_after_last_window_closed(&self, _app: &NSApplication) -> bool {
            true
        }
    }
);

impl AppDelegate {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        // SAFETY: `init` takes no arguments and returns the initialised object.
        unsafe { msg_send![Self::alloc(mtm), init] }
    }
}

fn main() {
    let mtm = MainThreadMarker::new().expect("main runs on the main thread");

    // Before anything is shown: a missing security setting means no browser.
    let frame = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(1200.0, 800.0));
    let problem = match Browser::new(mtm, frame) {
        // A build that lets the test site through must never be used to browse.
        Ok(_) if ALLOWS_TEST_ORIGIN => "this is a test build",
        Ok(browser) => return run(mtm, frame, &browser),
        Err(problem) => problem,
    };
    eprintln!("RustyJoe will not start: {problem}.");
    std::process::exit(1);
}

fn run(mtm: MainThreadMarker, frame: NSRect, browser: &Browser) {
    // Lets the build script confirm the checks above on the finished app.
    if std::env::args().nth(1).as_deref() == Some("--self-check") {
        println!("Every security setting is on.");
        return;
    }

    let app = NSApplication::sharedApplication(mtm);
    app.setActivationPolicy(NSApplicationActivationPolicy::Regular);
    // NSApplication keeps only a weak reference, so `delegate` must outlive `run`.
    let delegate = AppDelegate::new(mtm);
    app.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
    app.setMainMenu(Some(&main_menu(mtm, browser)));

    let window = main_window(mtm, frame);
    window.setContentView(Some(browser.view()));
    window.makeKeyAndOrderFront(None);
    // Ready for typing straight away.
    // SAFETY: `focusAddress:` is one of the browser's actions; its sender may be nil.
    let _: () = unsafe { msg_send![browser, focusAddress: None::<&AnyObject>] };
    // `rusty-joe example.com` opens that address, checked like a typed one.
    if let Some(address) = std::env::args()
        .nth(1)
        .filter(|argument| !argument.starts_with('-'))
    {
        browser.open_typed(&address);
    }
    app.run();
}

fn main_window(mtm: MainThreadMarker, frame: NSRect) -> Retained<NSWindow> {
    let style = NSWindowStyleMask::Titled
        | NSWindowStyleMask::Closable
        | NSWindowStyleMask::Miniaturizable
        | NSWindowStyleMask::Resizable
        // No title bar of its own: the close, minimise and zoom buttons sit
        // on the toolbar, which runs to the top of the window.
        | NSWindowStyleMask::FullSizeContentView;
    // SAFETY: the arguments are valid, and AppKit's release-on-close is switched off
    // straight away, so `Retained` is the only owner.
    let window = unsafe {
        let window = NSWindow::initWithContentRect_styleMask_backing_defer(
            NSWindow::alloc(mtm),
            frame,
            style,
            NSBackingStoreType::Buffered,
            false,
        );
        window.setReleasedWhenClosed(false);
        window
    };
    // The name is for Mission Control and the Dock; the window does not show it.
    window.setTitle(ns_string!("RustyJoe"));
    window.setTitleVisibility(NSWindowTitleVisibility::Hidden);
    window.setTitlebarAppearsTransparent(true);
    window.setMovableByWindowBackground(true);
    window.setContentMinSize(NSSize::new(880.0, 620.0));
    // Never let macOS save this window and bring it back after a restart.
    window.setRestorable(false);
    window.center();
    window
}

/// One menu command. With no target it goes to whatever has the keyboard,
/// which is how Copy and Paste reach both the address bar and the page.
fn item(
    mtm: MainThreadMarker,
    title: &str,
    action: Sel,
    key: &str,
    target: Option<&AnyObject>,
) -> Retained<NSMenuItem> {
    // SAFETY: every action passed in below takes the sender as its one
    // argument, and the target outlives the menu.
    unsafe {
        let item = NSMenuItem::initWithTitle_action_keyEquivalent(
            NSMenuItem::alloc(mtm),
            &NSString::from_str(title),
            Some(action),
            &NSString::from_str(key),
        );
        item.setTarget(target);
        item
    }
}

fn add_menu(mtm: MainThreadMarker, bar: &NSMenu, title: &str, items: &[Retained<NSMenuItem>]) {
    let menu = NSMenu::initWithTitle(NSMenu::alloc(mtm), &NSString::from_str(title));
    for item in items {
        menu.addItem(item);
    }
    let holder = NSMenuItem::new(mtm);
    holder.setSubmenu(Some(&menu));
    bar.addItem(&holder);
}

/// Every control in the window is also here, with a keyboard shortcut.
fn main_menu(mtm: MainThreadMarker, browser: &Browser) -> Retained<NSMenu> {
    let browser: Option<&AnyObject> = Some(browser);
    let bar = NSMenu::new(mtm);
    // On most keyboards + needs Shift, so Command-= zooms in as well.
    let plain_zoom_in = item(mtm, "Zoom In", sel!(zoomIn:), "=", browser);
    plain_zoom_in.setHidden(true);
    plain_zoom_in.setAllowsKeyEquivalentWhenHidden(true);

    add_menu(
        mtm,
        &bar,
        "RustyJoe",
        &[
            item(mtm, "Close Window", sel!(performClose:), "w", None),
            item(mtm, "Quit RustyJoe", sel!(terminate:), "q", None),
        ],
    );
    add_menu(
        mtm,
        &bar,
        "File",
        &[item(mtm, "Open File…", sel!(openFile:), "o", browser)],
    );
    add_menu(
        mtm,
        &bar,
        "Edit",
        &[
            item(mtm, "Cut", sel!(cut:), "x", None),
            item(mtm, "Copy", sel!(copy:), "c", None),
            item(mtm, "Paste", sel!(paste:), "v", None),
            item(mtm, "Select All", sel!(selectAll:), "a", None),
        ],
    );
    add_menu(
        mtm,
        &bar,
        "View",
        &[
            item(mtm, "Reload", sel!(reloadPage:), "r", browser),
            item(mtm, "Stop", sel!(stopLoading:), ".", browser),
            NSMenuItem::separatorItem(mtm),
            item(mtm, "Zoom In", sel!(zoomIn:), "+", browser),
            plain_zoom_in,
            item(mtm, "Zoom Out", sel!(zoomOut:), "-", browser),
            item(mtm, "Actual Size", sel!(zoomToActualSize:), "0", browser),
        ],
    );
    add_menu(
        mtm,
        &bar,
        "Go",
        &[
            item(mtm, "Back", sel!(goBack:), "[", browser),
            item(mtm, "Forward", sel!(goForward:), "]", browser),
            NSMenuItem::separatorItem(mtm),
            item(mtm, "Type an Address", sel!(focusAddress:), "l", browser),
        ],
    );
    bar
}
