//! D777: `UuidAttr` (PostgreSQL's lenient uuid cast) and `ArrayAttr<T>` (array literal cast).
//! The cast is dialect-free; the round trip runs on SQLite (text storage via json) and PG.

use loco_orm::types::{
    parse_pg_array_literal, parse_uuid_lenient, Attr, ArrayAttr, IntegerAttr, StringAttr, UuidAttr,
};
use loco_orm::Uuid;

const CANON: &str = "a0eebc99-9c0b-4ef8-bb6d-6bb9bd380a11";

#[test]
fn uuid_formats_postgres_accepts_all_cast_to_one_value() {
    let want = Uuid::parse_str(CANON).unwrap();
    for ok in [
        CANON,
        "A0EEBC99-9C0B-4EF8-BB6D-6BB9BD380A11",
        "{a0eebc99-9c0b-4ef8-bb6d-6bb9bd380a11}",
        "a0eebc999c0b4ef8bb6d6bb9bd380a11",
        "a0ee-bc99-9c0b-4ef8-bb6d-6bb9-bd38-0a11",
        "{a0eebc999c0b4ef8bb6d6bb9bd380a11}",
        "  a0eebc99-9c0b-4ef8-bb6d-6bb9bd380a11  ",
    ] {
        assert_eq!(parse_uuid_lenient(ok), Some(want), "{ok}");
        assert_eq!(Attr::<UuidAttr>::cast(ok).unwrap().map(|a| a.0), Some(want));
    }
}

#[test]
fn uuid_blank_or_invalid_is_nil() {
    for bad in [
        "",
        "   ",
        "not-a-uuid",
        "a0eebc99-9c0b-4ef8-bb6d-6bb9bd380a1",
        "a0eebc99-9c0b-4ef8-bb6d-6bb9bd380a111",
        "{a0eebc99-9c0b-4ef8-bb6d-6bb9bd380a11",
        "a0eebc99-9c0b-4ef8-bb6d-6bb9bd380a11}",
        "a0eebc9-99c0b-4ef8-bb6d-6bb9bd380a11",
        "g0eebc99-9c0b-4ef8-bb6d-6bb9bd380a11",
    ] {
        assert_eq!(parse_uuid_lenient(bad), None, "{bad:?}");
        assert!(Attr::<UuidAttr>::cast(bad).unwrap().is_none());
    }
}

#[test]
fn array_literal_parser() {
    let lit = |s| parse_pg_array_literal(s);
    assert_eq!(lit("{}"), Some(vec![]));
    assert_eq!(
        lit("{1,2,3}"),
        Some(vec![Some("1".into()), Some("2".into()), Some("3".into())])
    );
    assert_eq!(
        lit(r#"{"a b","c\"d",NULL,null,"NULL"}"#),
        Some(vec![
            Some("a b".into()),
            Some(r#"c"d"#.into()),
            None,
            None,
            Some("NULL".into())
        ])
    );
    // nested braces flatten
    assert_eq!(
        lit("{{1,2},{3,4}}"),
        Some(vec![
            Some("1".into()),
            Some("2".into()),
            Some("3".into()),
            Some("4".into())
        ])
    );
    assert_eq!(lit("not-an-array"), None);
    assert_eq!(lit(""), None);
    assert_eq!(lit("{1,2"), None);
    assert_eq!(lit("{1,2}x"), None);
}

#[test]
fn array_attr_casts_elements() {
    let ints = |s: &str| {
        Attr::<ArrayAttr<IntegerAttr<i64>>>::cast(s)
            .unwrap()
            .map(|a| a.0)
    };
    assert_eq!(ints("{1,2,3}"), Some(vec![1, 2, 3]));
    assert_eq!(ints(""), Some(vec![]));
    assert_eq!(ints("not-an-array"), Some(vec![]));
    assert_eq!(ints("{1.9,\"2\",NULL}"), Some(vec![1, 2]));
    let strs = Attr::<ArrayAttr<StringAttr<255>>>::cast("{a,\"b c\"}")
        .unwrap()
        .map(|a| a.0);
    assert_eq!(strs, Some(vec!["a".to_owned(), "b c".to_owned()]));
}
