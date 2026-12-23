use address_policy::{ALLOWS_TEST_ORIGIN, Address, Refusal, is_test_origin};

#[track_caller]
fn typed(input: &str, expected: &str) {
    let address = Address::from_typed(input).unwrap_or_else(|e| panic!("{input:?}: {e:?}"));
    assert_eq!(address.as_str(), expected, "typed {input:?}");
}

#[track_caller]
fn refused(input: &str, expected: Refusal) {
    assert_eq!(
        Address::from_typed(input),
        Err(expected.clone()),
        "typed {input:?}"
    );
    if !input.is_empty() {
        assert_eq!(Address::from_page(input), Err(expected), "page {input:?}");
    }
}

#[track_caller]
fn refused_typed(input: &str, expected: Refusal) {
    assert_eq!(Address::from_typed(input), Err(expected), "typed {input:?}");
}

#[test]
fn opens_https_and_adds_the_scheme() {
    typed("example.com", "https://example.com/");
    typed("  example.com\n", "https://example.com/");
    typed("https://example.com", "https://example.com/");
    typed("HTTPS://EXAMPLE.COM/Path", "https://example.com/Path");
    typed(
        "example.com:8443/a?b=c#d",
        "https://example.com:8443/a?b=c#d",
    );
    typed("example.com:443", "https://example.com/");
    typed("example.com/a/../b", "https://example.com/b");
    typed(
        "example.com/?next=http://other.example",
        "https://example.com/?next=http://other.example",
    );
    typed("my_site.example.com", "https://my_site.example.com/");
}

#[test]
fn page_addresses_are_never_completed() {
    assert!(Address::from_page("https://example.com/a").is_ok());
    for input in ["example.com", "//example.com", "/path", ""] {
        assert_eq!(
            Address::from_page(input),
            Err(Refusal::NotAnAddress),
            "{input:?}"
        );
    }
}

#[test]
fn upgrades_unencrypted_addresses_to_https() {
    typed("http://guestbook.example/", "https://guestbook.example/");
    typed("HTTP://guestbook.example", "https://guestbook.example/");
    typed("http:guestbook.example", "https://guestbook.example/");
    // Each scheme's own default port is dropped; any other port is kept.
    typed(
        "http://guestbook.example:80/a",
        "https://guestbook.example/a",
    );
    typed(
        "http://guestbook.example:443/",
        "https://guestbook.example/",
    );
    typed(
        "http://guestbook.example:8080/",
        "https://guestbook.example:8080/",
    );
    let upgraded = Address::from_page("http://guestbook.example/a?b#c").unwrap();
    assert_eq!(upgraded.as_str(), "https://guestbook.example/a?b#c");
    // The app is told, so it can explain a failure to connect.
    assert!(upgraded.was_http());
    assert!(!Address::from_page(upgraded.as_str()).unwrap().was_http());
    // The upgrade is no way around the other rules.
    refused("http://bank.example@evil.example/", Refusal::ContainsLogin);
    refused("http://127.0.0.1/", Refusal::NotAnAddress);
    refused("http://router/", Refusal::NotAnAddress);
}

#[test]
fn refuses_everything_that_is_not_a_web_page() {
    for input in [
        "file:///etc/passwd",
        "data:text/html,<script>alert(1)</script>",
        "blob:https://example.com/1234",
        "javascript:alert(1)",
        "JaVaScRiPt:alert(1)",
        "about:blank",
        "ftp://example.com/",
        "ws://example.com/",
        "wss://example.com/",
        "mailto:joe@example.com",
        "view-source:https://example.com/",
        "x-apple.systempreferences:com.apple.preference",
        "itms-apps://example.com/app",
    ] {
        refused(input, Refusal::WrongKind);
    }
}

#[test]
fn nested_blob_addresses_do_not_crash() {
    // RUSTSEC-2026-0592 used this shape.
    let nested = format!("{}https://example.com/", "blob:".repeat(10_000));
    refused(&nested, Refusal::WrongKind);
}

#[test]
fn hidden_characters_cannot_disguise_a_scheme() {
    for input in [
        "java\nscript:alert(1)",
        "java\tscript:alert(1)",
        "https://exa\nmple.com/",
        "https://example.com/\0",
    ] {
        refused(input, Refusal::NotAnAddress);
    }
}

#[test]
fn refuses_words() {
    refused_typed("", Refusal::Empty);
    refused_typed(" \t\n", Refusal::Empty);
    for input in [
        "best pie near me",
        "pie",
        "what is example.com",
        "3.14",
        "...",
        "?",
        "é",
    ] {
        refused_typed(input, Refusal::NotAnAddress);
    }
}

#[test]
fn file_paths_are_not_sent_to_the_network() {
    for input in [
        "/etc.d/passwd",
        "~/notes.txt",
        "./notes.txt",
        "../notes.txt",
        "//example.com",
        "\\\\server.example\\share",
    ] {
        refused_typed(input, Refusal::NotAnAddress);
    }
}

#[test]
fn refuses_ip_addresses_and_local_names() {
    for input in [
        "https://127.0.0.1/",
        "https://2130706433/",
        "https://0x7f.1/",
        "https://0177.0.0.1/",
        "https://[::1]/",
        "https://[::ffff:127.0.0.1]:8443/",
        "https://localhost/",
        "https://localhost./",
        "https://router/",
    ] {
        refused(input, Refusal::NotAnAddress);
    }
    refused_typed("localhost:3000", Refusal::NotAnAddress);
    refused_typed("192.168.1.1", Refusal::NotAnAddress);
}

#[test]
fn refuses_names_kept_for_local_networks() {
    for input in [
        "https://printer.local/",
        "https://PRINTER.LOCAL:8443/",
        "https://app.localhost/",
        "https://nas.home.arpa/",
        "https://home.arpa/",
        "https://wiki.internal/",
        "http://printer.local/",
        // Other spellings of the same names.
        "https://printer.%6cocal/",
        "https://printer.ｌｏｃａｌ/",
        "https://printer。local/",
    ] {
        refused(input, Refusal::NotAnAddress);
    }
    refused_typed("printer.local", Refusal::NotAnAddress);
    // Public names that only contain those words.
    typed("local.example.com", "https://local.example.com/");
    typed("notlocal.example", "https://notlocal.example/");
    typed("example.arpa", "https://example.arpa/");
}

#[test]
fn refuses_malformed_domains() {
    let long_label = format!("https://{}.com/", "a".repeat(64));
    let long_name = format!("https://{}com/", "a.".repeat(126));
    for input in [
        "https://",
        "https://example..com/",
        "https://.example.com/",
        "https://example.com./",
        "https://exam*ple.com/",
        "https://example.com:99999/",
        "https://xn--a.example/",
        "https://%00.example/",
        &long_label,
        &long_name,
    ] {
        refused(input, Refusal::NotAnAddress);
    }
}

#[test]
fn refuses_logins_in_addresses() {
    for input in [
        "https://bank.example@evil.example/",
        "https://joe:secret@example.com/",
        "https://:secret@example.com/",
    ] {
        refused(input, Refusal::ContainsLogin);
    }
    refused_typed("joe@example.com", Refusal::ContainsLogin);
    // An @ after the domain is ordinary.
    typed("example.com/@joe", "https://example.com/@joe");
}

#[test]
fn lookalike_domains_show_in_full() {
    #[track_caller]
    fn host(input: &str, expected: &str) {
        assert_eq!(
            Address::from_typed(input).unwrap().host(),
            expected,
            "{input:?}"
        );
    }
    host("https://аpple.com/", "xn--pple-43d.com"); // Cyrillic а
    host("bücher.example", "xn--bcher-kva.example");
    host("paypa1.com", "paypa1.com");
    // Alternative ways to write plain ASCII come out as plain ASCII.
    host("https://ｅｘａｍｐｌｅ.com/", "example.com");
    host("https://example。com/", "example.com");
    host("https://ex%61mple.com/", "example.com");
    // Backslashes and @ cannot make another domain look like the real one.
    host("https://evil.example\\@bank.example/", "evil.example");
    host("https://evil.example/@bank.example", "evil.example");
    host("https://evil.example#@bank.example", "evil.example");
}

#[test]
fn refuses_oversized_addresses() {
    let path = |length| format!("https://example.com/{}", "a".repeat(length));
    assert!(Address::from_typed(&path(60_000)).is_ok());
    refused(&path(64 * 1024), Refusal::NotAnAddress);
}

#[test]
#[cfg(not(feature = "test-origin"))]
fn ordinary_builds_refuse_the_test_site() {
    const { assert!(!ALLOWS_TEST_ORIGIN) };
    assert!(!is_test_origin("http://127.0.0.1:8377/"));
    refused("http://127.0.0.1:8377/", Refusal::NotAnAddress);
}

#[test]
#[cfg(feature = "test-origin")]
fn test_builds_allow_the_test_site_and_nothing_near_it() {
    const { assert!(ALLOWS_TEST_ORIGIN) };
    typed("http://127.0.0.1:8377/a?b", "http://127.0.0.1:8377/a?b");
    assert!(is_test_origin("http://127.0.0.1:8377/a"));
    for input in [
        "http://127.0.0.1:8377",
        "http://127.0.0.1:83770/",
        "http://127.0.0.1:8378/",
        "http://127.0.0.1/",
        "https://127.0.0.1:8377/",
        "http://127.0.0.1:8377@evil.example/",
        "http://127.0.0.1:8377.evil.example/",
    ] {
        assert!(!is_test_origin(input), "{input:?}");
        assert!(Address::from_page(input).is_err(), "{input:?}");
    }
}
