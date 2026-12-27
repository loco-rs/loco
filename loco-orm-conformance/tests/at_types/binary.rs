//! `binary_test.rb`. `test_unicode_input_casting` (a number assigned to a string column,
//! `*_before_type_cast`) is assignment casting (R04).
use loco_orm::types::{Attr, StringAttr};
use loco_orm_conformance::models::Binary;
use loco_orm_conformance::oracle::unchecked;
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn binary__test_mixed_encoding() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    // `str = "\x80".force_encoding("ASCII-8BIT")`: a byte that is not UTF-8, next to a UTF-8 name.
    let binary = Binary::new()
        .set(Binary::name, "いただきます！")
        .set(Binary::data, vec![0x80_u8])
        .create()
        .on(&tx)
        .await
        .unwrap_or_else(|e| panic!("create: {e}"));
    let binary = binary
        .reload()
        .on(&tx)
        .await
        .unwrap_or_else(|e| panic!("reload: {e}"));
    check("L16", &binary.data);
    check("L20", &binary.name);
}

/// The three files of `FIXTURES`, read as bytes (`File.read(..).force_encoding("ASCII-8BIT")`).
const FILES: [&[u8]; 3] = [
    include_bytes!("assets/flowers.jpg"),
    include_bytes!("assets/example.log"),
    include_bytes!("assets/test.txt"),
];

#[tokio::test]
async fn binary__test_load_save() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    Binary::query()
        .all_rows()
        .delete_all()
        .on(&tx)
        .await
        .unwrap_or_else(|e| panic!("delete_all: {e}"));
    for (n, data) in FILES.iter().enumerate() {
        let bin = Binary::new().set(Binary::data, data.to_vec());
        check(&format!("L32#{n}"), &bin.attribute(Binary::data));
        let bin = bin
            .create()
            .on(&tx)
            .await
            .unwrap_or_else(|e| panic!("create: {e}"));
        check(&format!("L35#{n}"), &bin.data);
        let reloaded = bin
            .reload()
            .on(&tx)
            .await
            .unwrap_or_else(|e| panic!("reload: {e}"));
        check(&format!("L37#{n}"), &reloaded.data);
    }
}

// A row that was `na(R04)` (unit XN, D3302): a number given to a string column is its text.

/// The `Encoding` assertions name Ruby string encodings.
#[track_caller]
fn encodings(keys: &[&str]) {
    for key in keys {
        loco_orm_conformance::oracle::unchecked(
            key,
            &["assert_equal"],
            "a `String` is UTF-8 and a `Vec<u8>` is bytes, by their type",
        );
    }
}

/// `name_before_type_cast`.
const NOT_KEPT: &str = "a typed record does not keep the value it was given before the cast";

#[tokio::test]
async fn binary__test_unicode_input_casting() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    // `Binary.new(name: 123, data: "text")`: `name` casts to "123".
    let name = Attr::<StringAttr<{ usize::MAX }>>::cast(123_i64).unwrap();
    let draft = Binary::new()
        .set(Binary::name, name.map(|name| name.0))
        .set(Binary::data, b"text".to_vec());
    check("L47", &draft.attribute(Binary::name));
    for key in ["L48", "L56", "L63"] {
        unchecked(key, &["assert_equal"], NOT_KEPT);
    }
    encodings(&["L49", "L50"]);
    let saved = draft
        .create()
        .on(&tx)
        .await
        .unwrap_or_else(|e| panic!("create: {e}"));
    check("L55", &saved.name);
    encodings(&["L57", "L58"]);
    let found = Binary::find(saved.id)
        .on(&tx)
        .await
        .unwrap_or_else(|e| panic!("find: {e}"));
    check("L62", &found.name);
    encodings(&["L64"]);
}
