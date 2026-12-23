//! `type/boolean_test.rb`. A Ruby symbol casts as its name does.

use loco_orm::cast::BooleanAttr;
use loco_orm::types::{AttributeInput, AttributeType};
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn am__type__boolean__test_type_cast_boolean() {
    let _cx = Cx::active_model().await;
    let cast = |key: &str, input: AttributeInput| {
        check(key, &BooleanAttr::cast(input).unwrap());
    };
    cast("L10", "".into());
    cast("L11", None::<bool>.into());
    cast("L13", true.into());
    cast("L14", 1.into());
    cast("L15", "1".into());
    cast("L16", "t".into());
    cast("L17", "T".into());
    cast("L18", "true".into());
    cast("L19", "TRUE".into());
    cast("L20", "on".into());
    cast("L21", "ON".into());
    cast("L22", " ".into());
    cast("L23", "\u{3000}\r\n".into());
    cast("L24", "\0".into());
    cast("L25", "SOMETHING RANDOM".into());
    cast("L26", "1".into());
    cast("L27", "t".into());
    cast("L28", "T".into());
    cast("L29", "true".into());
    cast("L30", "TRUE".into());
    cast("L31", "on".into());
    cast("L32", "ON".into());
    cast("L35", false.into());
    cast("L36", 0.into());
    cast("L37", "0".into());
    cast("L38", "f".into());
    cast("L39", "F".into());
    cast("L40", "false".into());
    cast("L41", "FALSE".into());
    cast("L42", "off".into());
    cast("L43", "OFF".into());
    cast("L44", "0".into());
    cast("L45", "f".into());
    cast("L46", "F".into());
    cast("L47", "false".into());
    cast("L48", "FALSE".into());
    cast("L49", "off".into());
    cast("L50", "OFF".into());
}
