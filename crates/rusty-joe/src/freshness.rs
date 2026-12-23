//! Warns when the Mac, or this copy of the app, has fallen behind.
//!
//! WebKit's flaws are fixed only by macOS updates, so an out-of-date Mac is an
//! out-of-date browser. Nothing here uses the network: the Mac's version is
//! compared with a list written into the app, and because that list ages, the
//! app also says so once it is old itself.

use std::time::{SystemTime, UNIX_EPOCH};

use objc2_foundation::NSProcessInfo;

type Version = (isize, isize, isize);

/// The newest release of each macOS line this app runs on, from Apple's
/// security releases page (support.apple.com/en-us/100100) on 23 December 2026.
const NEWEST_MACOS: [Version; 2] = [(26, 7, 5), (27, 3, 1)];

const MAX_AGE_IN_DAYS: u64 = 60;

/// The day this copy was built, counted from 1970. The build script sets it;
/// a build made any other way has none and never counts as old.
const BUILD_DAY: Option<&str> = option_env!("RUSTY_JOE_BUILD_DAY");

/// What to tell the user on the start screen, if anything.
pub fn warnings(macos: Version, build_day: Option<u64>, today: u64) -> Vec<&'static str> {
    let mut warnings = Vec::new();
    if NEWEST_MACOS
        .iter()
        .any(|&newest| newest.0 == macos.0 && macos < newest)
    {
        warnings.push(
            "This Mac is missing macOS security updates. The engine that shows web pages is \
             only fixed by updating macOS.",
        );
    }
    if build_day.is_some_and(|built| today.saturating_sub(built) > MAX_AGE_IN_DAYS) {
        warnings.push(
            "This copy of RustyJoe is over 60 days old and can no longer tell whether macOS \
             is up to date. Build it again.",
        );
    }
    warnings
}

/// The warnings for this Mac, today.
pub fn current() -> Vec<&'static str> {
    let macos = NSProcessInfo::processInfo().operatingSystemVersion();
    let macos = (macos.majorVersion, macos.minorVersion, macos.patchVersion);
    let today = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs() / 86_400);
    warnings(macos, BUILD_DAY.and_then(|day| day.parse().ok()), today)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_up_to_date_mac_and_a_fresh_build_are_quiet() {
        assert!(warnings((26, 7, 5), Some(1000), 1000).is_empty());
        assert!(warnings((27, 3, 1), Some(1000), 1060).is_empty());
        // Newer than anything this copy knows about.
        assert!(warnings((27, 4, 0), None, 99_999).is_empty());
        assert!(warnings((28, 0, 0), None, 0).is_empty());
    }

    #[test]
    fn an_old_macos_is_called_out() {
        for macos in [(26, 4, 0), (26, 7, 3), (26, 7, 4), (27, 0, 0), (27, 3, 0)] {
            assert_eq!(warnings(macos, None, 0).len(), 1, "{macos:?}");
        }
    }

    #[test]
    fn an_old_build_is_called_out() {
        assert_eq!(warnings((27, 3, 1), Some(1000), 1061).len(), 1);
        assert_eq!(warnings((26, 4, 0), Some(1000), 2000).len(), 2);
        // A clock set to before the build is not an old build.
        assert!(warnings((27, 3, 1), Some(1000), 10).is_empty());
    }
}
