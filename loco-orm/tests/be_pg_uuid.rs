//! Rails' lenient UUID cast (`uuid_test.rb`: acceptable regex, formats, blank/invalid as nil,
//! format change is not a change).
use loco_orm::types::{parse_uuid_lenient, Attr, UuidAttr};

const CANON: &str = "a0eebc99-9c0b-4ef8-bb6d-6bb9bd380a11";

fn cast(s: &str) -> Option<String> {
    Attr::<UuidAttr>::cast(s).unwrap().map(|a| a.0.to_string())
}

#[test]
fn acceptable_formats_cast_to_the_canonical_text() {
    for ok in [
        "A0EEBC99-9C0B-4EF8-BB6D-6BB9BD380A11",
        "{a0eebc99-9c0b-4ef8-bb6d-6bb9bd380a11}",
        "a0eebc999c0b4ef8bb6d6bb9bd380a11",
        "a0ee-bc99-9c0b-4ef8-bb6d-6bb9-bd38-0a11",
        "{a0eebc99-9c0b4ef8-bb6d6bb9-bd380a11}",
    ] {
        assert_eq!(cast(ok).as_deref(), Some(CANON), "{ok}");
    }
    // not RFC 4122 (variant nibble), but PostgreSQL accepts it, so does Rails
    assert!(cast("{a0eebc99-9c0b-4ef8-fb6d-6bb9bd380a11}").is_some());
    // the same text in another format is the same value: nothing to mark dirty
    let a = Attr::<UuidAttr>::cast("abcd-0123-4567-89ef-dead-beef-0101-1010").unwrap();
    let b = Attr::<UuidAttr>::cast("{ABCD01234567-89EF-DEADBEEF-01011010}").unwrap();
    assert_eq!(a, b);
}

#[test]
fn everything_else_is_nil() {
    for bad in [
        "",
        "foobar",
        "Z0000C99-9C0B-4EF8-BB6D-6BB9BD380A11",
        "a0eebc999r0b4ef8ab6d6bb9bd380a11",
        "a0ee-bc99------4ef8-bb6d-6bb9-bd38-0a11",
        "{a0eebc99-bb6d6bb9-bd380a11}",
        "{a0eebc99-9c0b4ef8-bb6d6bb9-bd380a11",
        "a0eebc99-9c0b4ef8-bb6d6bb9-bd380a11}",
    ] {
        assert_eq!(cast(bad), None, "{bad}");
        assert_eq!(parse_uuid_lenient(bad), None, "{bad}");
    }
    // not strings: Rails' array, hash, 0, 0.0 and true are all invalid
    assert!(Attr::<UuidAttr>::cast(0_i64).unwrap().is_none());
    assert!(Attr::<UuidAttr>::cast(0.0_f64).unwrap().is_none());
    assert!(Attr::<UuidAttr>::cast(true).unwrap().is_none());
    assert!(Attr::<UuidAttr>::cast(serde_json::json!([CANON]))
        .unwrap()
        .is_none());
    assert!(Attr::<UuidAttr>::cast(serde_json::json!({}))
        .unwrap()
        .is_none());
}
