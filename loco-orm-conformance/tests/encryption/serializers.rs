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

#[tokio::test]
async fn encryption__message_serializer__test_serializes_messages() {
    let _cx = Cx::new(&[]).await;
    let m = built();
    check_held("L14", &["assert_equal"], json_round(&m) == m);
}

#[tokio::test]
async fn encryption__message_serializer__test_serializes_messages_with_nested_messages_in_their_headers(
) {
    let _cx = Cx::new(&[]).await;
    let m = built_nested();
    check_held("L22", &["assert_equal"], json_round(&m) == m);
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
    let deep = r#"{"p":"YQ==","h":{"a":{"p":"YQ==","h":{"b":{"p":"YQ=="}}}}}"#;
    raises("L72", DECRYPTION, JsonSerializer::load(deep));
}

#[tokio::test]
async fn encryption__message_pack_message_serializer__test_serializes_messages() {
    let _cx = Cx::new(&[]).await;
    let m = built();
    check_held("L15", &["assert_equal"], pack_round(&m) == m);
}

#[tokio::test]
async fn encryption__message_pack_message_serializer__test_serializes_messages_with_nested_messages_in_their_headers(
) {
    let _cx = Cx::new(&[]).await;
    let m = built_nested();
    check_held("L23", &["assert_equal"], pack_round(&m) == m);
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
    let mut innermost = Message::new(Some(b"c".to_vec()));
    innermost.add_header("x", "y").unwrap();
    let mut mid = Message::new(Some(b"b".to_vec()));
    mid.add_header("inner", Header::Message(Box::new(innermost)))
        .unwrap();
    let mut outer = Message::new(Some(b"a".to_vec()));
    outer
        .add_header("mid", Header::Message(Box::new(mid)))
        .unwrap();
    raises(
        "L55",
        DECRYPTION,
        MessagePackSerializer::load(&MessagePackSerializer::dump(&outer)),
    );
}
