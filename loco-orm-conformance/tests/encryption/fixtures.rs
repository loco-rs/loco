//! `encrypted_fixtures_test.rb`: fixtures of an encrypted model are written encrypted.
use loco_orm::fixtures::Fixtures;
use loco_orm::{Encrypted, EncryptedDocument};
use loco_orm_conformance::prelude::*;

use super::common::*;
use super::models::*;

#[model(table_name = "encrypted_books")]
pub struct FxBook {
    pub id: Id<FxBook, i32>,
    pub author_id: Option<i64>,
    pub format: Option<String>,
    pub name: Option<Encrypted<DetDown>>,
    pub original_name: Option<Encrypted<Plain>>,
}

/// `EncryptedBook`: `encrypts :name, deterministic: true`.
#[model(table_name = "encrypted_books")]
pub struct FxPlainBook {
    pub id: Id<FxPlainBook, i32>,
    pub author_id: Option<i64>,
    pub format: Option<String>,
    pub name: Option<Encrypted<Det>>,
}

/// `encrypted_books` with its `json` column: `encrypts :metadata` stores the encrypted message as a JSON value.
#[model(table_name = "encrypted_books")]
pub struct FxJsonBook {
    pub id: Id<FxJsonBook, i32>,
    pub author_id: Option<i64>,
    pub name: Option<String>,
    pub metadata: Option<EncryptedDocument<serde_json::Value, Plain>>,
}

#[model(table_name = "encrypted_books")]
pub struct FxJsonRaw {
    pub id: Id<FxJsonRaw, i32>,
    pub metadata: Option<loco_orm::Json<serde_json::Value>>,
}

const JSON_FIXTURES: &str = "
pickaxe:
  author_id: 1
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

/// `encrypted_books.yml`.
const BOOKS: &str = "
awdr:
  author_id: 1
  name: Agile Web Development with Rails
  format: paperback
";

/// `encrypted_book_that_ignores_cases.yml`. The preserved column (`original_name`), which Rails fills from `name`,
/// is given.
const IGNORES_CASES: &str = "
rfr:
  author_id: 1
  name: Ruby for Rails
  original_name: Ruby for Rails
  format: ebook
";

/// A fixture's id is the hash of its label (`ActiveRecord::FixtureSet.identify`); `encrypted_books.id` is an `integer`.
fn identify(label: &str) -> i32 {
    i32::try_from(loco_orm::fixtures::identify(label)).unwrap()
}

#[tokio::test]
async fn encryption__encrypted_fixtures__test_fixtures_get_encrypted_automatically() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let fx = Fixtures::new()
        .table::<FxPlainBook>(BOOKS)
        .unwrap()
        .encrypted::<Det>(FxPlainBook::name);
    fx.load().on(&tx).await.unwrap();
    let raw = FxRaw::find(identify("awdr")).on(&tx).await.unwrap();
    check(
        "L12",
        &Encrypted::<Det>::encrypted(raw.name.as_deref().unwrap()),
    );
}

#[tokio::test]
async fn encryption__encrypted_fixtures__test_preserved_columns_due_to_ignore_case_true_gets_encrypted_automatically(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let fx = Fixtures::new()
        .table::<FxBook>(IGNORES_CASES)
        .unwrap()
        .encrypted::<DetDown>(FxBook::name)
        .encrypted::<Plain>(FxBook::original_name);
    fx.load().on(&tx).await.unwrap();
    let book = FxBook::find(identify("rfr")).on(&tx).await.unwrap();
    let name = |b: &FxBook| IcName::read(b.name.as_ref(), b.original_name.as_ref());
    check("L17", &name(&book));
    assert_encrypted_attribute!(
        "L18",
        &tx,
        book,
        FxRaw,
        name,
        |b: &FxBook| b.name.as_ref().map(|n| n.0.clone()),
        |d: &FxRaw| d.name.clone().unwrap(),
        |s: &String| Encrypted::<DetDown>::decrypt_text(s).unwrap()
    );
    let hit = FxBook::find_by(FxBook::name.eq(IcName::query("Ruby for Rails")))
        .on(&tx)
        .await
        .unwrap();
    check_held("L20", &["assert"], hit.is_some_and(|b| b.id == book.id));
}

#[tokio::test]
async fn encryption__encrypted_fixtures__test_fixtures_for_json_columns_get_encrypted_automatically(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let fx = Fixtures::new()
        .table::<FxJsonBook>(JSON_FIXTURES)
        .unwrap()
        .encrypted_document::<Plain>(FxJsonBook::metadata);
    fx.load().on(&tx).await.unwrap();
    let id = identify("pickaxe");
    let book = FxJsonBook::find(id).on(&tx).await.unwrap();
    let raw = FxJsonRaw::find(id).on(&tx).await.unwrap();
    let stored = raw.metadata.unwrap().0.to_string();
    check("L27", &Encrypted::<Plain>::encrypted(&stored));
    // The stored value is the encrypted message as a JSON object; what it encrypts is the document's JSON text.
    let deserialize = |message: &serde_json::Value| -> serde_json::Value {
        let text = Encrypted::<Plain>::decrypt_text(&message.to_string()).unwrap();
        serde_json::from_str(&text).unwrap()
    };
    assert_encrypted_attribute!(
        "L28",
        &tx,
        book,
        FxJsonRaw,
        |b: &FxJsonBook| b.metadata.as_ref().map(|m| m.0.clone()),
        |d: &FxJsonRaw| d.metadata.clone().unwrap().0,
        deserialize
    );
}
