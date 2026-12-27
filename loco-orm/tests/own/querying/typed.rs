//! What a column type stores and reads.
use std::collections::BTreeMap;

use super::*;
use loco_orm::pg::Money;
use loco_orm::{raw, SerializedBlob};

type Prefs = BTreeMap<String, i64>;

#[model(table_name = "kept_docs")]
pub struct KeptDoc {
    pub id: Id<KeptDoc>,
    pub prefs: Option<SerializedBlob<Prefs>>,
    pub list: Option<SerializedBlob<Vec<i64>>>,
}

/// Rails' coder dumps the class' empty value as nil.
#[tokio::test]
async fn an_empty_document_of_a_blob_is_null() {
    for options in targets("own_qt_blob").await {
        let db = Db::connect_with(options).await.unwrap();
        let (key, blob) = if db.dialect() == Dialect::Postgres {
            ("bigserial PRIMARY KEY", "bytea")
        } else {
            ("INTEGER PRIMARY KEY", "blob")
        };
        run(
            &db,
            &format!("CREATE TABLE kept_docs (id {key}, prefs {blob}, list {blob})"),
        )
        .await;
        let empty = KeptDoc::new()
            .set(KeptDoc::prefs, SerializedBlob(Prefs::new()))
            .set(KeptDoc::list, SerializedBlob(Vec::new()))
            .create()
            .on(&db)
            .await
            .unwrap();
        let full = KeptDoc::new()
            .set(KeptDoc::list, SerializedBlob(vec![1]))
            .create()
            .on(&db)
            .await
            .unwrap();
        let nulls = "SELECT count(prefs), count(list) FROM kept_docs WHERE id = ";
        let kept = async |id: Id<KeptDoc>| {
            raw::query::<(i64, i64)>(&format!("{nulls}{}", id.into_inner()))
                .one()
                .on(&db)
                .await
                .unwrap()
        };
        assert_eq!(kept(empty.id).await, (0, 0));
        assert_eq!(kept(full.id).await, (0, 1));

        // It reads as the empty value, and setting that again is no change.
        let found = KeptDoc::find(empty.id).on(&db).await.unwrap();
        assert_eq!(found.list, Some(SerializedBlob(Vec::new())));
        let same = found
            .change()
            .set(KeptDoc::list, SerializedBlob(Vec::new()));
        assert!(!same.has_changes_to_save());
        assert!(!found
            .change()
            .set(KeptDoc::list, None)
            .has_changes_to_save());

        let full = full
            .change()
            .set(KeptDoc::list, SerializedBlob(Vec::new()))
            .update()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(kept(full.id).await, (0, 0));
    }
}

/// What Rails' `OID::Money#cast` makes of a text (`-0.0` is zero).
#[test]
fn money_reads_the_number_a_text_starts_with() {
    let cases = [
        ("12abc", "12.0"),
        ("$12abc", "0.0"),
        ("abc", "0.0"),
        (" 12 ", "12.0"),
        ("1.5x", "1.5"),
        ("1,234.56", "1234.56"),
        ("-$2.34", "-2.34"),
        ("($5.67)", "-5.67"),
        ("$1e2", "0.0"),
        ("1_000", "1000.0"),
        ("12.", "12.0"),
        ("  $ 5", "0.0"),
        ("--5", "-0.0"),
        ("+5", "5.0"),
        (".5", "0.5"),
        ("1.2.3", "1.2"),
        ("$1.234,56", "1234.56"),
        ("$-5", "0.0"),
        ("$-5.00", "-5.0"),
        ("-$-5.00", "-0.0"),
        ("5-5.00", "5.0"),
        (" $1,234.56 ", "0.0"),
        (" (5.67)", "0.0"),
        ("5,000.00\n", "5000.0"),
        ("(5)", "-5.0"),
        ("(-5)", "-0.0"),
        ("1e3", "1000.0"),
        ("-12abc", "-12.0"),
        ("(12abc)", "-12.0"),
        ("$1,2,3.45", "123.45"),
        ("1.234.567,89", "1234567.89"),
        ("1,5", "1.0"),
        ("-.5", "-0.5"),
        ("1e-2", "0.01"),
        ("12,34.5", "12.0"),
        ("\u{a0}3", "0.0"),
        ("(5.00", "5.0"),
        ("(-5.00)", "-0.0"),
        ("-(5.00)", "-0.0"),
        ("\n5", "5.0"),
        ("-", "-0.0"),
        ("()", "0.0"),
    ];
    for (text, amount) in cases {
        let amount: Decimal = amount.parse().unwrap();
        assert_eq!(Money::cast(text), Money(amount), "{text:?}");
    }
    // Past what a `Decimal` holds: its limit, which no `money` column takes, not zero.
    assert_eq!(Money::cast("1e999"), Money(Decimal::MAX));
    assert_eq!(Money::cast("-1e999"), Money(Decimal::MIN));
    assert_eq!(Money::cast("1e-999"), Money(Decimal::ZERO));
}

#[db_enum(native = "own_qt_kind")]
pub enum PetKind {
    #[stored("Cat")]
    Cat,
    #[stored("Big::Dog")]
    Dog,
}

#[model(table_name = "own_qt_pets", sti(column = kind))]
pub struct Pet {
    pub id: Id<Pet>,
    pub kind: Option<PetKind>,
}

#[model(table_name = "own_qt_pets", sti(column = kind, kinds = [PetKind::Dog], within = [Pet]))]
pub struct Dog {
    pub id: Id<Dog>,
    pub kind: PetKind,
}

/// `sti_name` is the stored text whatever type the column has.
#[tokio::test]
async fn the_name_of_a_subtype_is_its_label_in_a_native_enum() {
    assert_eq!(Dog::sti_name(), "Big::Dog");
    assert_eq!(Pet::sti_name(), "Pet");
    for options in targets("own_qt_kind").await {
        let db = Db::connect_with(options).await.unwrap();
        if db.dialect() == Dialect::Postgres {
            run(&db, "CREATE TYPE own_qt_kind AS ENUM ('Cat', 'Big::Dog')").await;
            run(
                &db,
                "CREATE TABLE own_qt_pets (id bigserial PRIMARY KEY, kind own_qt_kind)",
            )
            .await;
            Dog::new().create().on(&db).await.unwrap();
            let text = raw::query::<(String,)>("SELECT kind::text FROM own_qt_pets")
                .one()
                .on(&db)
                .await
                .unwrap();
            assert_eq!(text.0, Dog::sti_name());
        }
    }
}
