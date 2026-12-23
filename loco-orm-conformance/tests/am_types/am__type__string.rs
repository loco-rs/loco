//! `type/string_test.rb`.

use loco_orm::types::{AttributeInput, AttributeType, StringAttr};
use loco_orm_conformance::prelude::*;

type Text = StringAttr<0>;

fn cast(input: impl Into<AttributeInput>) -> String {
    Text::cast(input.into()).unwrap().unwrap()
}

#[tokio::test]
async fn am__type__string__test_type_casting() {
    let _cx = Cx::active_model().await;
    check("L10", &cast(true));
    check("L11", &cast(false));
    check("L12", &cast(123));
}

#[tokio::test]
async fn am__type__string__test_values_are_duped_coming_out() {
    let _cx = Cx::active_model().await;
    let s = "foo".to_owned();
    let (cast, deserialized) = (cast(s.as_str()), Text::deserialize(s.clone()));
    check_held("L39", &["refute_same"], cast.as_ptr() != s.as_ptr());
    check("L40", &cast);
    check_held("L41", &["refute_same"], deserialized.as_ptr() != s.as_ptr());
    check("L42", &deserialized);
}
