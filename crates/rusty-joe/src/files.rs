//! Opens rHTML files that are on this Mac.
//!
//! RustyJoe opens no `file:` address, and that does not change. The files the
//! user chooses together in the Open panel are instead given addresses of the
//! app's own making, `rhtml://<number>/<name>`, with one number for the whole
//! choice. When WebKit asks for such an address, this module answers: with a
//! page's text, as rHTML, which then becomes a page the way an rHTML document
//! from the web does (`rhtml.rs`), or with a picture.
//!
//! What keeps this narrow:
//!
//! - Only rHTML pages (`.mess`) and pictures get an address. A page is
//!   answered as text, never as HTML, so nothing in it can run.
//! - The number is one nobody can guess, and nothing of a file's place on
//!   the disk is in its address. The browser lets no page from the web send
//!   the user to one (see `browser.rs`). Only the user gets there: by
//!   choosing the files, by a link from one chosen page to another of the
//!   same choice, or by going back, forward or reloading.
//! - A page is answered only as the page itself, and a picture only to a
//!   page of the same choice. Nothing else can ask for either.
//! - Nothing the user did not choose is ever answered, so whatever a page
//!   needs from its folder has to be chosen along with it.

use std::cell::RefCell;
use std::hash::{BuildHasher, Hasher, RandomState};
use std::io::Read;
use std::path::{Path, PathBuf};

use objc2::rc::Retained;
use objc2::runtime::{NSObject, NSObjectProtocol, ProtocolObject};
use objc2::{AnyThread, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{
    NSAlert, NSAlertFirstButtonReturn, NSModalResponseOK, NSOpenPanel, NSPopUpButton,
};
use objc2_foundation::{
    NSData, NSError, NSPoint, NSRect, NSSize, NSString, NSURLResponse, ns_string,
};
use objc2_web_kit::{WKURLSchemeHandler, WKURLSchemeTask, WKWebView};

/// The kind of address the app gives to a chosen file.
pub const SCHEME: &str = "rhtml";

/// What a load fails with when the file behind an address cannot be shown.
pub const ERROR_DOMAIN: &str = "RustyJoeFiles";

/// The longest picture that is answered, in bytes.
const MAX_PICTURE: u64 = 16 * 1024 * 1024;

/// What a chosen file is, by the end of its name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    /// An rHTML page.
    Page,
    /// A picture, and what WebKit is told it is.
    Picture(&'static str),
}

/// A file the user chose, and the address it was given.
struct Chosen {
    address: String,
    path: PathBuf,
    kind: Kind,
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

fn kind(path: &Path) -> Option<Kind> {
    let extension = path.extension()?.to_str()?.to_ascii_lowercase();
    Some(match extension.as_str() {
        hopeless::EXTENSION => Kind::Page,
        "png" => Kind::Picture("image/png"),
        "jpg" | "jpeg" => Kind::Picture("image/jpeg"),
        "gif" => Kind::Picture("image/gif"),
        "webp" => Kind::Picture("image/webp"),
        "svg" => Kind::Picture("image/svg+xml"),
        _ => return None,
    })
}

/// The name a file goes by in its address: its own, if that can stand in an
/// address as it is, which is also what lets another page name it. A page
/// with any other name goes by a plain one, and can then only be opened, not
/// linked to. A picture with any other name is left out.
fn name_in_address(path: &Path, kind: Kind) -> Option<String> {
    let name = path.file_name()?.to_str()?;
    let plain = name.len() <= 255
        && !name.starts_with('.')
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'));
    match (plain, kind) {
        (true, _) => Some(name.to_owned()),
        (false, Kind::Page) => Some(format!("file.{}", hopeless::EXTENSION)),
        (false, Kind::Picture(_)) => None,
    }
}

/// Gives the files the user chose together their addresses, and returns the
/// address of the page to open: the first rHTML page among them. `None` if
/// there is no rHTML page. Files that are neither pages nor pictures are
/// left out. Whether a file can be read is found out when WebKit asks for
/// it, each time, so Reload shows the files as they are now.
pub fn admit(paths: &[PathBuf]) -> Option<String> {
    // As random as the seeds Rust gives its hash maps, which come from the
    // system. One number for the whole choice.
    let number = RandomState::new().build_hasher().finish();
    let mut together: Vec<Chosen> = Vec::new();
    for path in paths {
        let Some(kind) = kind(path) else { continue };
        let Some(name) = name_in_address(path, kind) else { continue };
        let address = format!("{SCHEME}://{number:016x}/{name}");
        // Two files cannot share an address. The first keeps it.
        if !together.iter().any(|known| known.address == address) {
            together.push(Chosen { address, path: path.clone(), kind });
        }
    }
    let page = together.iter().find(|chosen| chosen.kind == Kind::Page)?;
    let page = page.address.clone();
    CHOSEN.with_borrow_mut(|chosen| chosen.extend(together));
    Some(page)
}

/// The name of the chosen rHTML page behind an address, if there is one.
/// A picture's address has no page behind it.
pub fn name(address: &str) -> Option<String> {
    CHOSEN.with_borrow(|chosen| {
        let known = chosen.iter().find(|known| known.address == address)?;
        (known.kind == Kind::Page).then_some(())?;
        Some(known.path.file_name()?.to_string_lossy().into_owned())
    })
}

/// Whether two of the app's addresses belong to files chosen together.
pub fn chosen_together(one: &str, other: &str) -> bool {
    // Up to the number and the stroke after it: `rhtml://0123456789abcdef/`.
    let choice = |address: &str| {
        let rest = address.strip_prefix(SCHEME)?.strip_prefix("://")?;
        let end = rest.find('/')?;
        Some(rest[..end].to_owned())
    };
    choice(one).is_some() && choice(one) == choice(other)
}

/// What to answer when `wanted` is asked for by the page at `page`: the
/// file's contents and what they are. `None` if no chosen file is behind the
/// address, if this page may not have it, or if the file cannot be read, is
/// too long or, for a page, is not UTF-8.
fn answer(wanted: &str, page: &str) -> Option<(Vec<u8>, Kind)> {
    let (path, kind) = CHOSEN.with_borrow(|chosen| {
        let known = chosen.iter().find(|known| known.address == wanted)?;
        Some((known.path.clone(), known.kind))
    })?;
    let limit = match kind {
        // Only as the page itself, never as part of another page.
        Kind::Page if wanted == page => crate::rhtml::MAX_LENGTH as u64,
        // Only for a page that was chosen along with it.
        Kind::Picture(_) if name(page).is_some() && chosen_together(wanted, page) => MAX_PICTURE,
        _ => return None,
    };
    let mut contents = Vec::new();
    std::fs::File::open(path)
        .ok()?
        .take(limit + 1)
        .read_to_end(&mut contents)
        .ok()?;
    let fits = contents.len() as u64 <= limit;
    let readable = kind != Kind::Page || std::str::from_utf8(&contents).is_ok();
    (fits && readable).then_some((contents, kind))
}

/// Asks the user for files, with the system's own Open panel: a page, and
/// with it whatever it needs from its folder. In the sandbox, the files
/// chosen there are the only ones the app may then read. The page to open
/// comes first in what is returned.
pub fn choose(mtm: MainThreadMarker) -> Option<Vec<PathBuf>> {
    let panel = NSOpenPanel::openPanel(mtm);
    panel.setCanChooseDirectories(false);
    panel.setAllowsMultipleSelection(true);
    panel.setMessage(Some(ns_string!(
        "Choose an rHTML page (.mess). Choose its pictures and the pages it links to along with it."
    )));
    if panel.runModal() != NSModalResponseOK {
        return None;
    }
    let mut paths: Vec<PathBuf> = panel
        .URLs()
        .to_vec()
        .iter()
        .filter_map(|url| Some(PathBuf::from(url.path()?.to_string())))
        .collect();

    // With several pages among them, the user says which one to open.
    let pages: Vec<usize> = (0..paths.len())
        .filter(|&index| kind(&paths[index]) == Some(Kind::Page))
        .collect();
    if pages.len() > 1 {
        let first = pages[which_page(mtm, &pages.iter().map(|&index| &*paths[index]).collect::<Vec<_>>())?];
        let page = paths.remove(first);
        paths.insert(0, page);
    }
    Some(paths)
}

/// Asks which of several chosen pages to open. `None` if the user thinks
/// better of it.
fn which_page(mtm: MainThreadMarker, pages: &[&Path]) -> Option<usize> {
    let frame = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(300.0, 26.0));
    let list = NSPopUpButton::initWithFrame_pullsDown(NSPopUpButton::alloc(mtm), frame, false);
    for page in pages {
        let name = page.file_name().unwrap_or_default().to_string_lossy();
        list.addItemWithTitle(&NSString::from_str(&name));
    }
    let alert = NSAlert::new(mtm);
    alert.setMessageText(ns_string!("Which page first?"));
    alert.setInformativeText(ns_string!(
        "You chose several rHTML pages. One opens now, and its links lead to the others."
    ));
    alert.setAccessoryView(Some(&list));
    alert.addButtonWithTitle(ns_string!("Open"));
    alert.addButtonWithTitle(ns_string!("Cancel"));
    if alert.runModal() != NSAlertFirstButtonReturn {
        return None;
    }
    usize::try_from(list.indexOfSelectedItem())
        .ok()
        .filter(|&index| index < pages.len())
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
            let (wanted, page) = (address(request.URL()), address(request.mainDocumentURL()));
            let found = wanted.zip(page).and_then(|(wanted, page)| answer(&wanted, &page));
            // SAFETY: valid objects, in the order WebKit asks for: the
            // response, the data, the end. Or the failure alone.
            unsafe {
                match (request.URL(), found) {
                    (Some(url), Some((contents, kind))) => {
                        let (what, written) = match kind {
                            Kind::Page => (hopeless::MIME_TYPE, Some(ns_string!("utf-8"))),
                            Kind::Picture(what) => (what, None),
                        };
                        let response =
                            NSURLResponse::initWithURL_MIMEType_expectedContentLength_textEncodingName(
                                NSURLResponse::alloc(),
                                &url,
                                Some(&NSString::from_str(what)),
                                contents.len() as isize,
                                written,
                            );
                        task.didReceiveResponse(&response);
                        task.didReceiveData(&NSData::with_bytes(&contents));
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

    fn paths(names: &[&str]) -> Vec<PathBuf> {
        names.iter().map(|name| Path::new("/tmp/rusty joe").join(name)).collect()
    }

    #[test]
    fn a_choice_needs_a_page() {
        for names in [
            &["page.html"][..],
            &["page.mess.html", "page", "mess", "notes.txt"],
            &["logo.svg", "cat.jpg"],
            &[],
        ] {
            assert_eq!(admit(&paths(names)), None, "{names:?}");
        }
    }

    #[test]
    fn files_chosen_together_share_a_number_and_keep_their_names() {
        let page = admit(&paths(&["cat.jpg", "tutorial.mess", "hello.MESS", "logo.svg", "notes.txt"]))
            .expect("the first page");
        assert!(is_file(&page) && page.ends_with("/tutorial.mess"), "{page}");
        assert_eq!(page.len(), "rhtml://".len() + 16 + "/tutorial.mess".len());
        // Nothing of the folder is in the address.
        assert!(!page.contains("tmp") && !page.contains("rusty"), "{page}");
        let beside = |name: &str| page.replace("tutorial.mess", name);
        assert_eq!(name(&page).as_deref(), Some("tutorial.mess"));
        assert_eq!(name(&beside("hello.MESS")).as_deref(), Some("hello.MESS"));
        // Pictures have addresses, but are not pages.
        assert_eq!(name(&beside("logo.svg")), None);
        assert!(chosen_together(&page, &beside("logo.svg")));
        // What is neither is left out, and so is what was never chosen.
        assert!(answer(&beside("notes.txt"), &page).is_none());
        assert_eq!(name(&beside("other.mess")), None);

        // Chosen again, the same files get another number.
        let again = admit(&paths(&["tutorial.mess"])).unwrap();
        assert_ne!(again, page);
        assert!(!chosen_together(&again, &page));
    }

    #[test]
    fn a_name_that_cannot_stand_in_an_address_is_not_used() {
        let page = admit(&paths(&["My Page.mess", "my cat.jpg", "ünïcode.mess", ".hidden.mess"])).unwrap();
        assert!(page.ends_with("/file.mess"), "{page}");
        assert_eq!(name(&page).as_deref(), Some("My Page.mess"));
        assert!(!page.contains("Page"));
        // The picture with a space in its name is left out, and the other
        // pages would need the plain name that is already taken.
        assert_eq!(name(&page.replace("file.mess", "my%20cat.jpg")), None);
        assert_eq!(name(&page.replace("file.mess", ".hidden.mess")), None);
    }

    #[test]
    fn addresses_nobody_was_given_lead_nowhere() {
        let unknown = "rhtml://0123456789abcdef/file.mess";
        assert!(is_file(unknown));
        assert_eq!(name(unknown), None);
        assert!(answer(unknown, unknown).is_none());
        for other in ["https://example.org/file.mess", "rhtmlx://a/file.mess", "file:///a.mess", ""] {
            assert!(!is_file(other), "{other}");
            assert!(!chosen_together(other, other), "{other}");
        }
        assert!(!chosen_together("rhtml://a/x.mess", "rhtml://b/x.mess"));
        assert!(chosen_together("rhtml://a/x.mess", "rhtml://a/y.svg"));
    }

    #[test]
    fn files_are_answered_only_to_those_who_may_have_them() {
        let folder = std::env::temp_dir().join(format!("rusty-joe-files-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let write = |name: &str, bytes: &[u8]| {
            let path = folder.join(name);
            std::fs::write(&path, bytes).unwrap();
            path
        };
        let limit = crate::rhtml::MAX_LENGTH;
        let page = admit(&[
            write("page.mess", b"OH DEAR\n"),
            write("other.mess", b"OH DEAR\n"),
            write("dot.gif", b"GIF89a"),
            write("not-text.mess", &[0xFF, 0xFE, 0x00]),
            write("longest.mess", &vec![b' '; limit]),
            write("too-long.mess", &vec![b' '; limit + 1]),
            folder.join("missing.mess"),
        ])
        .unwrap();
        let beside = |name: &str| page.replace("page.mess", name);
        let stranger = admit(&[write("stranger.mess", b"OH DEAR\n")]).unwrap();

        // A page is answered as the page itself, and as nothing else.
        assert_eq!(answer(&page, &page), Some((b"OH DEAR\n".to_vec(), Kind::Page)));
        assert!(answer(&page, &beside("other.mess")).is_none());
        assert!(answer(&page, "https://example.org/").is_none());
        // A picture is answered to a page chosen with it, and to nobody else.
        let picture = beside("dot.gif");
        assert_eq!(
            answer(&picture, &page),
            Some((b"GIF89a".to_vec(), Kind::Picture("image/gif")))
        );
        assert!(answer(&picture, &picture).is_none());
        assert!(answer(&picture, &stranger).is_none());
        assert!(answer(&picture, "https://example.org/").is_none());
        assert!(answer(&picture, &beside("never-chosen.mess")).is_none());

        // Only readable text of a sane length is a page.
        for (name, good) in [
            ("longest.mess", true),
            ("too-long.mess", false),
            ("not-text.mess", false),
            ("missing.mess", false),
        ] {
            let address = beside(name);
            assert_eq!(answer(&address, &address).is_some(), good, "{name}");
        }
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn pictures_are_told_apart_by_name() {
        for (name, what) in [
            ("a.png", "image/png"),
            ("a.JPG", "image/jpeg"),
            ("a.jpeg", "image/jpeg"),
            ("a.gif", "image/gif"),
            ("a.webp", "image/webp"),
            ("a.svg", "image/svg+xml"),
        ] {
            assert_eq!(kind(Path::new(name)), Some(Kind::Picture(what)), "{name}");
        }
        assert_eq!(kind(Path::new("a.mess")), Some(Kind::Page));
        for name in ["a.html", "a.js", "a.css", "a.pdf", "a", "a.svgz"] {
            assert_eq!(kind(Path::new(name)), None, "{name}");
        }
    }
}
