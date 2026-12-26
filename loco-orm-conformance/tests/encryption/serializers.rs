//! `message_serializer_test.rb` and `message_pack_message_serializer_test.rb`.
use loco_orm::crypto::*;
use loco_orm::msgpack::MessagePackSerializer;
use loco_orm_conformance::oracle::check_holds;
use loco_orm_conformance::prelude::*;
use serde_json::json;

use super::common::*;

const DECRYPTION: &str = "ActiveRecord::Encryption::Errors::Decryption";
const ENCODING: &str = "ActiveRecord::Encryption::Errors::Encoding";

fn json_round(m: &Message) -> Message {
    JsonSerializer::load(&JsonSerializer::dump(m)).unwrap()
}

fn pack_round(m: &Message) -> Message {
    MessagePackSerializer::load(&MessagePackSerializer::dump(m)).unwrap()
}

/// `Message.new(payload: "some payload", headers: { key_1: "1" })`, or with another message in its headers.
fn message(nested: bool) -> Message {
    let mut message = Message::new(Some(b"some payload".to_vec()));
    message.add_header("key_1", "1").unwrap();
    if nested {
        let mut inner = Message::new(Some(b"some other secret payload".to_vec()));
        inner.add_header("some_header", "some other value").unwrap();
        message
            .add_header("other_message", Header::Message(Box::new(inner)))
            .unwrap();
    }
    message
}

/// `message.headers[:other_message].headers[:yet_another_message] = Message.new(..)`: a second level of nesting.
fn twice_nested() -> Message {
    let mut innermost = Message::new(Some(b"yet some other secret payload".to_vec()));
    innermost
        .add_header("some_header", "yet some other value")
        .unwrap();
    let mut other = Message::new(Some(b"some other secret payload".to_vec()));
    other.add_header("some_header", "some other value").unwrap();
    other
        .add_header("yet_another_message", Header::Message(Box::new(innermost)))
        .unwrap();
    let mut message = message(false);
    message
        .add_header("other_message", Header::Message(Box::new(other)))
        .unwrap();
    message
}

/// A message as Rails recorded it.
fn message_object(message: &Message) -> serde_json::Value {
    let headers: serde_json::Map<String, serde_json::Value> = message
        .headers
        .keys()
        .map(|name| {
            let value = match message.headers.get(name) {
                Some(Header::Str(text)) => json!(text),
                Some(Header::Message(inner)) => message_object(inner),
                other => panic!("header {other:?}"),
            };
            (format!(":{name}"), value)
        })
        .collect();
    let payload = message.payload.as_deref().map(String::from_utf8_lossy);
    json!({
        "__object": "ActiveRecord::Encryption::Message",
        "ivars": {
            "@payload": payload,
            "@headers": {
                "__object": "ActiveRecord::Encryption::Properties",
                "ivars": { "@data": headers },
            },
        },
    })
}

#[tokio::test]
async fn encryption__message_serializer__test_serializes_messages() {
    let _cx = Cx::new(&[]).await;
    let m = message(false);
    let back = json_round(&m);
    check("L14", &(back == m).then(|| message_object(&back)));
}

#[tokio::test]
async fn encryption__message_serializer__test_serializes_messages_with_nested_messages_in_their_headers(
) {
    let _cx = Cx::new(&[]).await;
    let m = message(true);
    let back = json_round(&m);
    check("L22", &(back == m).then(|| message_object(&back)));
}

#[tokio::test]
async fn encryption__message_serializer__test_won_t_load_classes_from_json() {
    let _cx = Cx::new(&[]).await;
    let payload = r#"{"p":"U29tZSBwYXlsb2Fk","json_class":"MessageSerializerTest::SomeClassThatWillNeverExist"}"#;
    check(
        "L32",
        &serde_json::from_str::<serde_json::Value>(payload).unwrap(),
    );
    check_holds("L34", JsonSerializer::load(payload).is_ok());
}

#[tokio::test]
async fn encryption__message_serializer__test_detects_random_json_data_and_raises_a_decryption_error(
) {
    let _cx = Cx::new(&[]).await;
    raises(
        "L38",
        DECRYPTION,
        JsonSerializer::load(&json!("hey there").to_string()),
    );
}

#[tokio::test]
async fn encryption__message_serializer__test_detects_random_json_hashes_and_raises_a_decryption_error(
) {
    let _cx = Cx::new(&[]).await;
    raises(
        "L44",
        DECRYPTION,
        JsonSerializer::load(&json!({"some": "other data"}).to_string()),
    );
}

#[tokio::test]
async fn encryption__message_serializer__test_detects_json_hashes_with_a_p_key_that_is_not_encoded_in_base64(
) {
    let _cx = Cx::new(&[]).await;
    raises(
        "L50",
        ENCODING,
        JsonSerializer::load(&json!({"p": "some data not encoded"}).to_string()),
    );
}

#[tokio::test]
async fn encryption__message_serializer__test_raises_decryption_when_trying_to_parse_message_with_more_than_one_nested_message(
) {
    let _cx = Cx::new(&[]).await;
    raises(
        "L72",
        DECRYPTION,
        JsonSerializer::load(&JsonSerializer::dump(&twice_nested())),
    );
}

#[tokio::test]
async fn encryption__message_pack_message_serializer__test_serializes_messages() {
    let _cx = Cx::new(&[]).await;
    let m = message(false);
    let back = pack_round(&m);
    check("L15", &(back == m).then(|| message_object(&back)));
}

#[tokio::test]
async fn encryption__message_pack_message_serializer__test_serializes_messages_with_nested_messages_in_their_headers(
) {
    let _cx = Cx::new(&[]).await;
    let m = message(true);
    let back = pack_round(&m);
    check("L23", &(back == m).then(|| message_object(&back)));
}

#[tokio::test]
async fn encryption__message_pack_message_serializer__test_detects_random_data_and_raises_a_decryption_error(
) {
    let _cx = Cx::new(&[]).await;
    raises("L27", DECRYPTION, MessagePackSerializer::load(b"hey there"));
}

#[tokio::test]
async fn encryption__message_pack_message_serializer__test_detects_random_json_hashes_and_raises_a_decryption_error(
) {
    let _cx = Cx::new(&[]).await;
    raises(
        "L33",
        DECRYPTION,
        MessagePackSerializer::load(json!({"some": "other data"}).to_string().as_bytes()),
    );
}

#[tokio::test]
async fn encryption__message_pack_message_serializer__test_raises_decryption_when_trying_to_parse_message_with_more_than_one_nested_message(
) {
    let _cx = Cx::new(&[]).await;
    raises(
        "L55",
        DECRYPTION,
        MessagePackSerializer::load(&MessagePackSerializer::dump(&twice_nested())),
    );
}
