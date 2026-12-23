//! Throws malformed addresses at the policy. It must never crash, and whatever it
//! lets through must be plainly safe when read back without the `url` crate.

#![no_main]

use address_policy::Address;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|input: &str| {
    for address in [Address::from_typed(input), Address::from_page(input)]
        .into_iter()
        .flatten()
    {
        check(&address);
    }
});

fn check(address: &Address) {
    let text = address.as_str();
    assert!(
        text.bytes().all(|b| b.is_ascii_graphic()),
        "unsafe character: {text:?}"
    );

    let rest = text
        .strip_prefix("https://")
        .expect("only https gets through");
    let authority = rest.split(['/', '?', '#', '\\']).next().unwrap();
    assert!(!authority.contains('@'), "hidden login: {text:?}");

    let host = match authority.split_once(':') {
        Some((host, port)) => {
            port.parse::<u16>().expect("port is a number");
            host
        }
        None => authority,
    };
    assert_eq!(host, address.host(), "displayed domain differs: {text:?}");
    assert!(host.contains('.'), "not a full domain: {text:?}");
    assert!(
        host.split('.').all(|label| !label.is_empty()
            && label
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"-_".contains(&b))),
        "odd domain: {text:?}"
    );
    for local in ["localhost", "local", "internal", "home.arpa"] {
        let rest = host.strip_suffix(local);
        assert!(
            !rest.is_some_and(|rest| rest.is_empty() || rest.ends_with('.')),
            "local name: {text:?}"
        );
    }
    // Every way of writing an IPv4 address ends in a number.
    let last = host.rsplit('.').next().unwrap();
    assert!(!last.starts_with(|c: char| c.is_ascii_digit()) || last.parse::<u64>().is_err());

    // Checking an approved address again must change nothing.
    for again in [Address::from_page(text), Address::from_typed(text)] {
        let again = again.expect("still approved");
        assert_eq!(again.as_str(), text);
        assert!(!again.was_http());
    }
}
