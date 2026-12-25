//! Opens rHTML files that are on this Mac.
//!
//! RustyJoe opens no `file:` address, and that does not change. A file the
//! user chooses is instead given an address of the app's own making,
//! `rhtml://<number>/file.mess`. When WebKit asks for that address, this
//! module answers with the file's text, as rHTML, and from there the file
//! becomes a page the way an rHTML document from the web does (`rhtml.rs`).
//!
//! What keeps this narrow:
//!
//! - Only a file whose name ends in `.mess` gets an address, and only as
//!   text. It is never handed to WebKit as HTML, so nothing in it can run.
//! - The address holds a number nobody can guess, not the file's place on
//!   the disk, and the browser lets no page send the user to one (see
//!   `browser.rs`). Only the user gets there: by choosing the file, or by
//!   going back, forward or reloading.
//! - The answer is given only when the address is the page itself. A page
//!   cannot ask for a file as a picture, a frame or anything else.
//! - Nothing beside the chosen file is served, so a page from a file has no
//!   pictures from its own folder and no links to its neighbours.

use std::cell::RefCell;
use std::hash::{BuildHasher, Hasher, RandomState};
use std::io::Read;
use std::path::{Path, PathBuf};

use objc2::rc::Retained;
use objc2::runtime::{NSObject, NSObjectProtocol, ProtocolObject};
use objc2::{AnyThread, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{NSModalResponseOK, NSOpenPanel};
use objc2_foundation::{NSData, NSError, NSString, NSURLResponse, ns_string};
use objc2_web_kit::{WKURLSchemeHandler, WKURLSchemeTask, WKWebView};

/// The kind of address the app gives to a chosen file.
pub const SCHEME: &str = "rhtml";

/// What a load fails with when the file behind an address cannot be shown.
pub const ERROR_DOMAIN: &str = "RustyJoeFiles";

/// A file the user chose, and the address it was given.
struct Chosen {
    address: String,
    path: PathBuf,
}

thread_local! {
    /// Every file chosen since launch. WebKit lives on the main thread, and
    /// so does this list.
    static CHOSEN: RefCell<Vec<Chosen>> = const { RefCell::new(Vec::new()) };
}

/// Whether an address is of the kind the app gives to files, whether or not
/// a file stands behind it.
pub fn is_file(address: &str) -> bool {
    address
        .strip_prefix(SCHEME)
        .is_some_and(|rest| rest.starts_with(':'))
}

/// Gives a file the user chose its address. `None` if the file is not rHTML
/// by its name. Whether it can be read is found out when WebKit asks for it,
/// each time, so Reload shows the file as it is now.
pub fn admit(path: &Path) -> Option<String> {
    let extension = path.extension()?.to_str()?;
    if !extension.eq_ignore_ascii_case(hopeless::EXTENSION) {
        return None;
    }
    CHOSEN.with_borrow_mut(|chosen| {
        if let Some(known) = chosen.iter().find(|known| known.path == path) {
            return Some(known.address.clone());
        }
        // As random as the seeds Rust gives its hash maps, which come from
        // the system.
        let number = RandomState::new().build_hasher().finish();
        let address = format!("{SCHEME}://{number:016x}/file.{}", hopeless::EXTENSION);
        chosen.push(Chosen {
            address: address.clone(),
            path: path.to_owned(),
        });
        Some(address)
    })
}

/// The name of the chosen file behind an address, if there is one.
pub fn name(address: &str) -> Option<String> {
    CHOSEN.with_borrow(|chosen| {
        let known = chosen.iter().find(|known| known.address == address)?;
        Some(known.path.file_name()?.to_string_lossy().into_owned())
    })
}

/// The text of the chosen file behind an address. `None` if there is no such
/// file, it cannot be read, it is too long, or it is not UTF-8.
fn text(address: &str) -> Option<Vec<u8>> {
    let path = CHOSEN.with_borrow(|chosen| {
        let known = chosen.iter().find(|known| known.address == address)?;
        Some(known.path.clone())
    })?;
    let limit = crate::rhtml::MAX_LENGTH as u64;
    let mut text = Vec::new();
    std::fs::File::open(path)
        .ok()?
        .take(limit + 1)
        .read_to_end(&mut text)
        .ok()?;
    (text.len() as u64 <= limit && std::str::from_utf8(&text).is_ok()).then_some(text)
}

/// Asks the user for a file, with the system's own Open panel. In the
/// sandbox, the file chosen there is the only one the app may then read.
pub fn choose(mtm: MainThreadMarker) -> Option<PathBuf> {
    let panel = NSOpenPanel::openPanel(mtm);
    panel.setCanChooseDirectories(false);
    panel.setAllowsMultipleSelection(false);
    panel.setMessage(Some(ns_string!("Choose an rHTML file: one whose name ends in .mess")));
    if panel.runModal() != NSModalResponseOK {
        return None;
    }
    Some(PathBuf::from(panel.URL()?.path()?.to_string()))
}

define_class!(
    // SAFETY: NSObject has no subclassing requirements, and Handler has no Drop.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "RustyJoeFiles"]
    pub struct Handler;

    // SAFETY: NSObjectProtocol has no safety requirements.
    unsafe impl NSObjectProtocol for Handler {}

    // SAFETY: each method below matches the signature WebKit declares.
    unsafe impl WKURLSchemeHandler for Handler {
        /// WebKit wants what is at one of the app's own addresses. The answer
        /// is given at once, in full, so there is never anything to stop.
        #[unsafe(method(webView:startURLSchemeTask:))]
        fn start(&self, _web_view: &WKWebView, task: &ProtocolObject<dyn WKURLSchemeTask>) {
            // SAFETY: a plain getter with no arguments.
            let request = unsafe { task.request() };
            let address = |url: Option<Retained<objc2_foundation::NSURL>>| {
                url.and_then(|url| url.absoluteString()).map(|text| text.to_string())
            };
            let (url, wanted) = (request.URL(), address(request.URL()));
            // Only as the page itself, never as part of another page.
            let is_page = wanted.is_some() && wanted == address(request.mainDocumentURL());
            let found = wanted.filter(|_| is_page).and_then(|wanted| text(&wanted));
            // SAFETY: valid objects, in the order WebKit asks for: the
            // response, the data, the end. Or the failure alone.
            unsafe {
                match (url, found) {
                    (Some(url), Some(text)) => {
                        let response =
                            NSURLResponse::initWithURL_MIMEType_expectedContentLength_textEncodingName(
                                NSURLResponse::alloc(),
                                &url,
                                Some(&NSString::from_str(hopeless::MIME_TYPE)),
                                text.len() as isize,
                                Some(ns_string!("utf-8")),
                            );
                        task.didReceiveResponse(&response);
                        task.didReceiveData(&NSData::with_bytes(&text));
                        task.didFinish();
                    }
                    _ => task.didFailWithError(&NSError::new(1, &NSString::from_str(ERROR_DOMAIN))),
                }
            }
        }

        #[unsafe(method(webView:stopURLSchemeTask:))]
        fn stop(&self, _web_view: &WKWebView, _task: &ProtocolObject<dyn WKURLSchemeTask>) {}
    }
);

/// The object WebKit asks for what is at the app's own addresses.
pub fn handler(mtm: MainThreadMarker) -> Retained<Handler> {
    // SAFETY: NSObject's plain `init`.
    unsafe { msg_send![Handler::alloc(mtm), init] }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_mess_files_get_an_address() {
        for name in ["page.html", "page.mess.html", "page", "mess", ".mess/page.txt", "page.svg"] {
            assert_eq!(admit(Path::new("/tmp").join(name).as_path()), None, "{name}");
        }
        let address = admit(Path::new("/tmp/rusty joe/My Page.MESS")).expect("an address");
        assert!(is_file(&address));
        assert_eq!(name(&address).as_deref(), Some("My Page.MESS"));
        // Nothing of the file's name or place is in the address.
        assert!(address.starts_with("rhtml://") && address.ends_with("/file.mess"));
        assert_eq!(address.len(), "rhtml://".len() + 16 + "/file.mess".len());
        assert!(!address.to_lowercase().contains("page") && !address.contains("tmp"));
    }

    #[test]
    fn a_file_keeps_its_address_and_no_two_share_one() {
        let first = admit(Path::new("/tmp/one.mess")).unwrap();
        let second = admit(Path::new("/tmp/two.mess")).unwrap();
        assert_ne!(first, second);
        assert_eq!(admit(Path::new("/tmp/one.mess")), Some(first));
    }

    #[test]
    fn addresses_nobody_was_given_lead_nowhere() {
        assert!(is_file("rhtml://0123456789abcdef/file.mess"));
        assert_eq!(name("rhtml://0123456789abcdef/file.mess"), None);
        assert_eq!(text("rhtml://0123456789abcdef/file.mess"), None);
        for other in ["https://example.org/file.mess", "rhtmlx://a/file.mess", "file:///a.mess", ""] {
            assert!(!is_file(other), "{other}");
        }
    }

    #[test]
    fn only_readable_text_of_a_sane_length_is_served() {
        let folder = std::env::temp_dir().join(format!("rusty-joe-files-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let file = |name: &str, bytes: &[u8]| {
            let path = folder.join(name);
            std::fs::write(&path, bytes).unwrap();
            admit(&path).unwrap()
        };
        assert_eq!(text(&file("good.mess", b"OH DEAR\n")).as_deref(), Some(&b"OH DEAR\n"[..]));
        assert_eq!(text(&file("not-text.mess", &[0xFF, 0xFE, 0x00])), None);
        let limit = crate::rhtml::MAX_LENGTH;
        assert!(text(&file("longest.mess", &vec![b' '; limit])).is_some());
        assert_eq!(text(&file("too-long.mess", &vec![b' '; limit + 1])), None);
        assert_eq!(text(&admit(&folder.join("missing.mess")).unwrap()), None);
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
