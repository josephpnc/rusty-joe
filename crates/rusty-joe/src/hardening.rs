//! Builds the one web view, with every security setting on, and checks that
//! each setting really took. Nothing is browsed unless [`check`] passes.

use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2::{MainThreadMarker, MainThreadOnly, msg_send};
use objc2_foundation::{NSRect, NSString};
use objc2_web_kit::{
    WKWebView, WKWebViewConfiguration, WKWebpagePreferences,
    WKWebpagePreferencesUpgradeToHTTPSPolicy, WKWebsiteDataStore,
};

use crate::page_view::PageView;
use crate::{files, protection, requests};

/// A configuration with every setting that [`check_configuration`] asks for.
pub fn configuration(
    mtm: MainThreadMarker,
) -> Result<Retained<WKWebViewConfiguration>, &'static str> {
    // SAFETY: `new` takes no arguments and returns an initialised object.
    let preferences = unsafe { WKWebpagePreferences::new(mtm) };
    protection::switch_on(&preferences)?;
    // SAFETY: a plain setter, given one of the values WebKit declares.
    unsafe {
        // WebKit's own https upgrade, on top of the address policy's.
        preferences.setPreferredHTTPSNavigationPolicy(
            WKWebpagePreferencesUpgradeToHTTPSPolicy::ErrorOnFailure,
        );
    }
    let local_addresses = requests::compile(mtm)?;

    // SAFETY: `new` takes no arguments, and the setters are given valid objects.
    // The configuration copies the preferences, so they must be complete first.
    let configuration = unsafe {
        let configuration = WKWebViewConfiguration::new(mtm);
        configuration.setDefaultWebpagePreferences(Some(&preferences));
        // Cookies, cache and storage live in memory and go when the app quits.
        configuration.setWebsiteDataStore(&WKWebsiteDataStore::nonPersistentDataStore(mtm));
        // Pages can neither open windows unasked nor cover the address bar.
        let preferences = configuration.preferences();
        preferences.setJavaScriptCanOpenWindowsAutomatically(false);
        preferences.setElementFullscreenEnabled(false);
        // WebKit checks each page against the system's list of sites reported
        // for phishing or malware. It does so by default; the browser relies
        // on it (see `page_view::has_warning`), so it is said outright.
        preferences.setFraudulentWebsiteWarningEnabled(true);
        // Nothing a page asks for may come from this Mac or its network.
        // WebKit offers no way to read this one back, so the hostile test
        // site checks it instead.
        configuration
            .userContentController()
            .addContentRuleList(&local_addresses);
        // The app's own addresses for rHTML files the user chose (`files.rs`).
        // They are answered by the app, never by the network or the disk.
        configuration.setURLSchemeHandler_forURLScheme(
            Some(ProtocolObject::from_ref(&*files::handler(mtm))),
            &NSString::from_str(files::SCHEME),
        );
        configuration
    };
    Ok(configuration)
}

/// Reads each setting back. The error says which one is missing.
pub fn check_configuration(configuration: &WKWebViewConfiguration) -> Result<(), &'static str> {
    // SAFETY: plain getters with no arguments.
    let (preferences, https, persistent, opens_windows, full_screen, known_bad) = unsafe {
        let preferences = configuration.defaultWebpagePreferences();
        let https = preferences.preferredHTTPSNavigationPolicy();
        let persistent = configuration.websiteDataStore().isPersistent();
        let general = configuration.preferences();
        let opens_windows = general.javaScriptCanOpenWindowsAutomatically();
        let full_screen = general.isElementFullscreenEnabled();
        let known_bad = general.isFraudulentWebsiteWarningEnabled();
        (preferences, https, persistent, opens_windows, full_screen, known_bad)
    };
    if !protection::is_on(&preferences) {
        return Err("WebKit's protection mode is off");
    }
    if https != WKWebpagePreferencesUpgradeToHTTPSPolicy::ErrorOnFailure {
        return Err("pages could fall back to unencrypted http");
    }
    if persistent {
        return Err("the session would be saved to disk");
    }
    if opens_windows {
        return Err("pages could open windows by themselves");
    }
    if full_screen {
        return Err("pages could take over the whole screen");
    }
    if !known_bad {
        return Err("sites reported as dangerous would not be checked for");
    }
    Ok(())
}

/// The hardened web view, already checked.
pub fn web_view(mtm: MainThreadMarker, frame: NSRect) -> Result<Retained<WKWebView>, &'static str> {
    let configuration = configuration(mtm)?;
    // SAFETY: WKWebView's own initialiser, with a valid frame and configuration.
    let page_view: Retained<PageView> = unsafe {
        msg_send![PageView::alloc(mtm), initWithFrame: frame, configuration: &*configuration]
    };
    let web_view = Retained::into_super(page_view);
    // SAFETY: setters that take a bool.
    unsafe {
        web_view.setInspectable(false);
        // A hard press on a link would otherwise open it in a pop-up preview.
        web_view.setAllowsLinkPreview(false);
    }
    check(&web_view)?;
    Ok(web_view)
}

/// Reads every setting back from a live web view.
pub fn check(web_view: &WKWebView) -> Result<(), &'static str> {
    // SAFETY: plain getters with no arguments.
    let (configuration, inspectable, previews) = unsafe {
        (
            web_view.configuration(),
            web_view.isInspectable(),
            web_view.allowsLinkPreview(),
        )
    };
    check_configuration(&configuration)?;
    if inspectable {
        return Err("the web inspector is on");
    }
    if previews {
        return Err("links could open in a preview window");
    }
    Ok(())
}
