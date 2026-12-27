//! Message, Properties and JSON message serializer rows: one test per Rails row of
//! `message_test`, `properties_test` and `message_serializer_test`.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::crypto::*;

fn kind<T: std::fmt::Debug>(r: Res<T>) -> ErrorKind {
    r.unwrap_err().kind()
}

// ---- message_test ---------------------------------------------------------------------------

#[test]
fn message_add_header_lets_you_add_headers() {
    let mut m = Message::new(Some(b"p".to_vec()));
    m.add_header("key", "value").unwrap();
    m.add_header("other", 3i64).unwrap();
    assert_eq!(m.headers.get("key"), Some(&Header::Str("value".into())));
    assert_eq!(m.headers.get("other"), Some(&Header::Int(3)));
}

#[test]
fn message_add_headers_lets_you_add_multiple_headers() {
    let mut extra = Properties::new();
    extra.add("a", "1").unwrap();
    extra.add("b", true).unwrap();
    let mut m = Message::new(None);
    m.add_headers(&extra).unwrap();
    assert_eq!(m.headers.len(), 2);
    assert_eq!(m.headers.get("b"), Some(&Header::Bool(true)));
}

#[test]
fn message_headers_cannot_be_overridden() {
    let mut m = Message::new(None);
    m.add_header("key", "value").unwrap();
    assert_eq!(
        kind(m.add_header("key", "other")),
        ErrorKind::EncryptedContentIntegrity
    );
    let mut again = Properties::new();
    again.add("key", "x").unwrap();
    assert_eq!(
        kind(m.add_headers(&again)),
        ErrorKind::EncryptedContentIntegrity
    );
    assert_eq!(m.headers.get("key"), Some(&Header::Str("value".into())));
}

#[test]
fn message_payload_is_nil_or_bytes() {
    // Rails raises for a payload that is not a string or nil; a payload here is
    // `Option<Vec<u8>>`, so only those two shapes exist, and both survive a round trip
    // (a nil payload needs a header, as an empty message dumps to `{}`).
    for payload in [None, Some(b"text".to_vec()), Some(Vec::new())] {
        let mut m = Message::new(payload);
        m.add_header("h", "v").unwrap();
        let back = JsonSerializer::load(&JsonSerializer::dump(&m)).unwrap();
        assert_eq!(back.payload, m.payload);
    }
}

// ---- properties_test ------------------------------------------------------------------------

#[test]
fn properties_behave_like_a_hash() {
    let mut p = Properties::new();
    assert!(p.is_empty());
    p.add("key", "value").unwrap();
    assert_eq!(p.get("key"), Some(&Header::Str("value".into())));
    assert!(p.contains("key"));
    assert!(!p.contains("missing"));
    assert_eq!(p.keys().collect::<Vec<_>>(), ["key"]);
    assert_eq!(p.len(), 1);
}

#[test]
fn properties_have_accessors_for_the_default_properties() {
    let mut p = Properties::new();
    assert!(p.iv().is_none() && p.auth_tag().is_none() && !p.compressed());
    p.add(IV, Header::Bytes(vec![1, 2])).unwrap();
    p.add(AUTH_TAG, Header::Bytes(vec![3])).unwrap();
    p.add(ENCRYPTED_DATA_KEY, Header::Bytes(vec![4])).unwrap();
    p.add(ENCRYPTED_DATA_KEY_ID, "key-id").unwrap();
    p.add(COMPRESSED, true).unwrap();
    assert_eq!(p.iv(), Some(&[1u8, 2][..]));
    assert_eq!(p.auth_tag(), Some(&[3u8][..]));
    assert_eq!(p.encrypted_data_key(), Some(&Header::Bytes(vec![4])));
    assert_eq!(p.encrypted_data_key_id(), Some("key-id"));
    assert!(p.compressed());
}

#[test]
fn properties_cannot_override_a_default_property() {
    let mut p = Properties::new();
    p.add(IV, Header::Bytes(vec![1])).unwrap();
    assert_eq!(
        kind(p.add(IV, Header::Bytes(vec![2]))),
        ErrorKind::EncryptedContentIntegrity
    );
    assert_eq!(p.iv(), Some(&[1u8][..]));
}

#[test]
fn properties_add_all_adds_every_property_passed() {
    let mut a = Properties::new();
    a.add("a", "1").unwrap();
    a.add("n", 2i64).unwrap();
    let mut b = Properties::new();
    b.add("c", false).unwrap();
    b.add_all(&a).unwrap();
    assert_eq!(b.len(), 3);
    assert_eq!(b.get("n"), Some(&Header::Int(2)));
    // adding the same set twice overrides, which is refused
    assert_eq!(kind(b.add_all(&a)), ErrorKind::EncryptedContentIntegrity);
}

// ---- message_serializer_test ----------------------------------------------------------------

fn sample() -> Message {
    let mut m = Message::new(Some(b"some payload".to_vec()));
    m.add_header(IV, Header::Bytes(vec![7; 12])).unwrap();
    m.add_header("note", "text").unwrap();
    m.add_header("count", 5i64).unwrap();
    m.add_header("flag", true).unwrap();
    m
}

#[test]
fn serializer_serializes_messages() {
    let m = sample();
    let text = JsonSerializer::dump(&m);
    let json: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert!(json["p"].is_string());
    assert_eq!(json["h"]["note"], "text");
    assert_eq!(json["h"]["count"], 5);
    assert_eq!(json["h"]["flag"], true);
    assert!(json["h"]["iv"].is_string(), "binary headers are base64");
    assert_eq!(JsonSerializer::load(&text).unwrap(), m);
}

#[test]
fn serializer_serializes_nested_messages_in_their_headers() {
    let mut m = Message::new(Some(b"outer".to_vec()));
    let mut inner = Message::new(Some(b"inner".to_vec()));
    inner.add_header("k", "v").unwrap();
    m.add_header("encrypted_key", Header::Message(Box::new(inner.clone())))
        .unwrap();
    let back = JsonSerializer::load(&JsonSerializer::dump(&m)).unwrap();
    assert_eq!(back, m);
    assert_eq!(
        back.headers.get("encrypted_key"),
        Some(&Header::Message(Box::new(inner)))
    );
}

#[test]
fn serializer_does_not_load_classes_from_json() {
    // Rails: `json_class` must not instantiate anything. Here a header or a document that names
    // a class is just a non-message and is refused.
    for text in [
        r#"{"json_class":"Object"}"#,
        r#"{"p":"YQ==","h":{"x":{"json_class":"Object"}}}"#,
    ] {
        assert_eq!(
            kind(JsonSerializer::load(text)),
            ErrorKind::Decryption,
            "{text}"
        );
    }
}

#[test]
fn serializer_detects_random_json_data() {
    for text in ["\"just a string\"", "42", "true", "null", "[1,2,3]"] {
        assert_eq!(
            kind(JsonSerializer::load(text)),
            ErrorKind::Decryption,
            "{text:?}"
        );
    }
    // `JSON::ParserError` is `Errors::Encoding` in Rails' `MessageSerializer#load`.
    for text in ["not json at all", ""] {
        assert_eq!(
            kind(JsonSerializer::load(text)),
            ErrorKind::Encoding,
            "{text:?}"
        );
    }
}

#[test]

fn serializer_detects_random_json_hashes() {
    for text in [r#"{"some":"hash"}"#, r#"{"a":1,"b":[2]}"#, "{}"] {
        assert_eq!(
            kind(JsonSerializer::load(text)),
            ErrorKind::Decryption,
            "{text}"
        );
    }
}

#[test]
fn serializer_detects_a_payload_that_is_not_base64() {
    assert_eq!(
        kind(JsonSerializer::load(r#"{"p":"not base64!","h":{}}"#)),
        // `decode_if_needed` rescues `ArgumentError` into `Errors::Encoding`.
        ErrorKind::Encoding
    );
    assert_eq!(
        kind(JsonSerializer::load(r#"{"p":"YQ==","h":{"iv":"***"}}"#)),
        ErrorKind::Encoding
    );
}

#[test]
fn serializer_refuses_other_data_types() {
    // Rails raises TypeError for a non-string input. `load` takes `&str`, so only the JSON value
    // kinds can arrive wrongly typed: a payload or header of another kind is a Decryption error.
    for text in [
        r#"{"p":5}"#,
        r#"{"p":["a"]}"#,
        r#"{"p":"YQ==","h":[1]}"#,
        r#"{"p":"YQ==","h":{"x":[1]}}"#,
    ] {
        assert_eq!(
            kind(JsonSerializer::load(text)),
            ErrorKind::Decryption,
            "{text}"
        );
    }
    // Rails' `ALLOWED_VALUE_CLASSES` has `Float` and `NilClass`.
    for (text, header) in [
        (r#"{"p":"YQ==","h":{"x":1.5}}"#, Header::Float(1.5)),
        (r#"{"p":"YQ==","h":{"x":null}}"#, Header::Null),
    ] {
        let message = JsonSerializer::load(text).unwrap();
        assert_eq!(message.headers.get("x"), Some(&header), "{text}");
    }
}

#[test]
fn serializer_refuses_more_than_one_nested_message() {
    let deep = r#"{"p":"YQ==","h":{"a":{"p":"YQ==","h":{"b":{"p":"YQ=="}}}}}"#;
    assert_eq!(kind(JsonSerializer::load(deep)), ErrorKind::Decryption);
}

/// `example_of_valid_values` of Rails' `properties_test.rb`; another type does not compile (`tests/ui/encryption__properties__*`).
#[test]
fn a_header_holds_every_kind_of_value_rails_allows() {
    let mut nested = Message::new(None);
    nested.add_header("inner", "x").unwrap();
    let values = [
        Header::from("a string"),
        Header::from(123),
        Header::from(123.5),
        Header::from(true),
        Header::from(false),
        Header::Null,
        Header::Message(Box::new(nested)),
    ];
    let mut message = Message::new(Some(b"p".to_vec()));
    for (at, value) in values.iter().enumerate() {
        message
            .add_header(&format!("some_value_{at}"), value.clone())
            .unwrap();
    }
    let text = JsonSerializer::dump(&message);
    assert_eq!(
        JsonSerializer::load(&text).unwrap().headers,
        message.headers
    );
}
