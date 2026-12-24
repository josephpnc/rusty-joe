//! Decides which addresses RustyJoe may open.
//!
//! Everything is refused unless it is a web address with an ordinary public
//! domain name, and `http:` is always rewritten to `https:`. An [`Address`] can
//! only be made here, so holding one proves that the check has passed.

use url::{Host, Url};

/// Longer addresses are refused before they are parsed.
const MAX_LENGTH: usize = 64 * 1024;

/// Names that are reserved for the Mac itself or the network it sits on, so they
/// never belong to a public site.
pub const LOCAL_SUFFIXES: [&str; 4] = ["localhost", "local", "internal", "home.arpa"];

/// The one address test builds may open without encryption: the hostile test
/// site on this Mac. Ordinary builds refuse it like any other local address.
const TEST_ORIGIN: &str = "http://127.0.0.1:8377/";

/// True only in a build made with the `test-origin` flag. Such a build must
/// never be packaged.
pub const ALLOWS_TEST_ORIGIN: bool = cfg!(feature = "test-origin");

/// Whether an address belongs to the test site, in a build that allows it.
pub fn is_test_origin(input: &str) -> bool {
    ALLOWS_TEST_ORIGIN && input.starts_with(TEST_ORIGIN)
}

/// An address that passed the policy, in its normalised form.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Address {
    url: Url,
    was_http: bool,
}

/// Why an address was refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// Nothing was typed.
    Empty,
    /// Not a web page: files, scripts, data, app links and so on.
    WrongKind,
    /// A user name or password in the address, which can disguise the real domain.
    ContainsLogin,
    /// Search words, IP addresses, local names, or anything else without a
    /// public domain name.
    NotAnAddress,
}

impl Address {
    /// Checks what the user typed. `https://` is added if no scheme was given.
    pub fn from_typed(input: &str) -> Result<Self, Refusal> {
        let input = input.trim();
        if input.is_empty() {
            return Err(Refusal::Empty);
        }
        if input.len() > MAX_LENGTH {
            return Err(Refusal::NotAnAddress);
        }
        if has_scheme(input) {
            return Self::from_page(input);
        }
        // Without this, the path `/etc.d/x` would be opened as the site `etc.d`.
        if !input.starts_with(char::is_alphanumeric) {
            return Err(Refusal::NotAnAddress);
        }
        Self::from_page(&format!("https://{input}"))
    }

    /// Checks a complete address that came from a page: a link or a redirect.
    pub fn from_page(input: &str) -> Result<Self, Refusal> {
        // The parser silently drops tabs and newlines, so `java\nscript:` would
        // change meaning. Real addresses never contain them.
        let unsafe_char = |c: char| c.is_whitespace() || c.is_control();
        if input.len() > MAX_LENGTH || input.contains(unsafe_char) {
            return Err(Refusal::NotAnAddress);
        }
        let mut url = Url::parse(input).map_err(|_| Refusal::NotAnAddress)?;
        if is_test_origin(input) {
            let was_http = false;
            return Ok(Self { url, was_http });
        }
        let was_http = url.scheme() == "http";
        if was_http {
            // Upgraded with no way back. Parsing the result again drops an
            // explicit `:443`, as for any other https address.
            let upgraded = format!("https{}", &url.as_str()["http".len()..]);
            url = Url::parse(&upgraded).map_err(|_| Refusal::NotAnAddress)?;
        }
        if url.scheme() != "https" {
            return Err(Refusal::WrongKind);
        }
        match url.host() {
            Some(Host::Domain(domain)) if is_domain_name(domain) && !is_local(domain) => {}
            _ => return Err(Refusal::NotAnAddress),
        }
        if !url.username().is_empty() || url.password().is_some() {
            return Err(Refusal::ContainsLogin);
        }
        Ok(Self { url, was_http })
    }

    /// Whether this was asked for as `http:` and upgraded. If it then fails to
    /// load, the site most likely has no encryption at all.
    pub fn was_http(&self) -> bool {
        self.was_http
    }

    /// The whole normalised address. This is the only form to hand to WebKit.
    pub fn as_str(&self) -> &str {
        self.url.as_str()
    }

    /// The real domain, always ASCII: lookalike letters show in `xn--` form.
    pub fn host(&self) -> &str {
        self.url.host_str().unwrap_or_default()
    }
}

/// Whether typed text names its own scheme. `example.com:8443` does not: a port
/// number follows its colon.
fn has_scheme(input: &str) -> bool {
    let Some((scheme, rest)) = input.split_once(':') else {
        return false;
    };
    let after_digits = rest.trim_start_matches(|c: char| c.is_ascii_digit());
    let is_port = after_digits.len() < rest.len()
        && (after_digits.is_empty() || after_digits.starts_with(['/', '?', '#']));
    !is_port
        && scheme.starts_with(|c: char| c.is_ascii_alphabetic())
        && scheme
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
}

/// At least two dot-separated labels, using only characters found in real domains.
fn is_domain_name(host: &str) -> bool {
    host.len() <= 253
        && host.contains('.')
        && host.split('.').all(|label| {
            (1..=63).contains(&label.len())
                && label
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
        })
}

/// Whether a normalised domain is, or sits under, one of [`LOCAL_SUFFIXES`].
fn is_local(host: &str) -> bool {
    LOCAL_SUFFIXES.iter().any(|suffix| {
        host.strip_suffix(suffix)
            .is_some_and(|rest| rest.is_empty() || rest.ends_with('.'))
    })
}
