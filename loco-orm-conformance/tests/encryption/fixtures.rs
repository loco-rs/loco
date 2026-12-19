//! `encrypted_fixtures_test.rb`: fixtures of an encrypted model are written encrypted.
use loco_orm::fixtures::Fixtures;
use loco_orm::{Encrypted, EncryptedDocument};
use loco_orm_conformance::prelude::*;

use super::models::*;

#[model(table_name = "encrypted_books")]
pub struct FxBook {
    pub id: Id<FxBook, i32>,
    pub name: Option<Encrypted<DetDown>>,
    pub original_name: Option<Encrypted<Plain>>,
}

/// `encrypted_books` with its `json` column: `encrypts :metadata` stores the encrypted message as a JSON value.
#[model(table_name = "encrypted_books")]
pub struct FxJsonBook {
    pub id: Id<FxJsonBook, i32>,
    pub name: Option<Encrypted<DetDown>>,
    pub metadata: Option<EncryptedDocument<serde_json::Value, Plain>>,
}

#[model(table_name = "encrypted_books")]
pub struct FxJsonRaw {
    pub id: Id<FxJsonRaw, i32>,
    pub metadata: Option<loco_orm::Json<serde_json::Value>>,
}

const JSON_FIXTURES: &str = "
pickaxe:
  name: Programming Ruby
  metadata:
    pages: 448
    edition: 4
";

#[model(table_name = "encrypted_books")]
pub struct FxRaw {
    pub id: Id<FxRaw, i32>,
    pub name: Option<String>,
    pub original_name: Option<String>,
}

const FIXTURES: &str = "
awdr:
  name: Agile Web Development with Rails
rfr:
  name: Ruby for Rails
  original_name: Ruby for Rails
";

fn fixtures() -> Fixtures {
    Fixtures::new()
        .table::<FxBook>(FIXTURES)
        .unwrap()
        .encrypted::<DetDown>(FxBook::name)
        .encrypted::<Plain>(FxBook::original_name)
}

async fn loaded(tx: &Transaction<'_>, label: &str) -> (FxBook, FxRaw) {
    let fx = fixtures();
    fx.load().on(tx).await.unwrap();
    // A fixture's id is the hash of its label (`ActiveRecord::FixtureSet.identify`); `encrypted_books.id` is an `integer`.
    let id = i32::try_from(loco_orm::fixtures::identify(label)).unwrap();
    let book = FxBook::find(Id::new(id)).on(tx).await.unwrap();
    let raw = FxRaw::find(Id::new(id)).on(tx).await.unwrap();
    (book, raw)
}

#[tokio::test]
async fn encryption__encrypted_fixtures__test_fixtures_get_encrypted_automatically() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let (_, raw) = loaded(&tx, "awdr").await;
    check(
        "L12",
        &Encrypted::<DetDown>::encrypted(raw.name.as_deref().unwrap()),
    );
}

#[tokio::test]
async fn encryption__encrypted_fixtures__test_preserved_columns_due_to_ignore_case_true_gets_encrypted_automatically(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let (book, raw) = loaded(&tx, "rfr").await;
    let name = IcName::read(book.name.as_ref(), book.original_name.as_ref()).unwrap();
    check("L17", &name);
    let stored = raw.name.as_deref().unwrap();
    for round in 0..2 {
        let base = 4 * round;
        check_held(
            &format!("L18#{base}"),
            &["refute_equal"],
            stored != "Ruby for Rails",
        );
        check_held(
            &format!("L18#{}", base + 1),
            &["refute_equal"],
            stored != "Ruby for Rails",
        );
        check(
            &format!("L18#{}", base + 2),
            &Encrypted::<DetDown>::decrypt_text(stored).unwrap(),
        );
        check(&format!("L18#{}", base + 3), &name);
    }
    let hit =
        FxBook::filter(FxBook::name.in_list(Encrypted::<DetDown>::candidates("Ruby for Rails")))
            .first()
            .on(&tx)
            .await
            .unwrap();
    check_held("L20", &["assert"], hit.is_some());
}

#[tokio::test]
async fn encryption__encrypted_fixtures__test_fixtures_for_json_columns_get_encrypted_automatically(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let fx = Fixtures::new()
        .table::<FxJsonBook>(JSON_FIXTURES)
        .unwrap()
        .encrypted::<DetDown>(FxJsonBook::name)
        .encrypted_document::<Plain>(FxJsonBook::metadata);
    fx.load().on(&tx).await.unwrap();
    let id = i32::try_from(loco_orm::fixtures::identify("pickaxe")).unwrap();
    let book = FxJsonBook::find(Id::new(id)).on(&tx).await.unwrap();
    let stored = FxJsonRaw::find(Id::new(id))
        .on(&tx)
        .await
        .unwrap()
        .metadata
        .unwrap()
        .0;
    let stored_text = stored.to_string();
    check("L27", &Encrypted::<Plain>::encrypted(&stored_text));
    let json = book.metadata.unwrap().0;
    let decrypted: serde_json::Value =
        serde_json::from_str(&Encrypted::<Plain>::decrypt_text(&stored_text).unwrap()).unwrap();
    for round in 0..2 {
        let base = 4 * round;
        check_held(&format!("L28#{base}"), &["refute_equal"], stored != json);
        check_held(
            &format!("L28#{}", base + 1),
            &["refute_equal"],
            stored != json,
        );
        check(&format!("L28#{}", base + 2), &decrypted);
        check(&format!("L28#{}", base + 3), &json);
    }
}
