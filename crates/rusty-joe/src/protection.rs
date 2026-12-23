//! WebKit's stronger protection mode, which switches off JavaScript's
//! just-in-time compiler and gives pages their own isolated processes.
//!
//! `objc2-web-kit` 0.3.2 has no binding for it, so the calls below are written
//! by hand from `WKWebpagePreferences.h` in the macOS SDK:
//!
//! ```objc
//! typedef NS_ENUM(NSInteger, WKSecurityRestrictionMode) { None, MaximizeCompatibility, Lockdown };
//! @property (nonatomic) WKSecurityRestrictionMode securityRestrictionMode API_AVAILABLE(macos(26.4));
//! ```

use objc2::{msg_send, sel};
use objc2_foundation::NSObjectProtocol;
use objc2_web_kit::WKWebpagePreferences;

const MAXIMIZE_COMPATIBILITY: isize = 1;
const LOCKDOWN: isize = 2;

/// Switches the protection mode on and reads it back.
pub fn switch_on(preferences: &WKWebpagePreferences) -> Result<(), &'static str> {
    if !preferences.respondsToSelector(sel!(setSecurityRestrictionMode:)) {
        return Err("this macOS has no WebKit protection mode");
    }
    // SAFETY: the method exists, as checked above. The header quoted at the top
    // of this file declares the property as an NSInteger, which is `isize`.
    let _: () =
        unsafe { msg_send![preferences, setSecurityRestrictionMode: MAXIMIZE_COMPATIBILITY] };
    if is_on(preferences) {
        Ok(())
    } else {
        Err("WebKit did not switch its protection mode on")
    }
}

/// Whether pages loaded with these preferences get the protection mode.
pub fn is_on(preferences: &WKWebpagePreferences) -> bool {
    if !preferences.respondsToSelector(sel!(securityRestrictionMode)) {
        return false;
    }
    // SAFETY: the method exists, as checked above, and returns an NSInteger.
    let mode: isize = unsafe { msg_send![preferences, securityRestrictionMode] };
    // A Mac in Lockdown Mode keeps the stricter level, which is fine.
    matches!(mode, MAXIMIZE_COMPATIBILITY | LOCKDOWN)
}
