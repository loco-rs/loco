//! Validationsx2 (XC, D2200): one model with the numericality, length, format and conditional options.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateItems;

impl Change for CreateItems {
    fn change(&self, s: &mut Schema) {
        s.create_table("items", |t| {
            t.id();
            t.string("title").limit(20);
            t.integer("pages").null();
            t.integer("copies").null();
            t.integer("rating").null();
            t.string("code").limit(10).null();
            t.string("tag").limit(10).null();
            t.string("slug").limit(10).null();
            t.string("status").limit(10);
            t.string("reason").limit(20).null();
            t.string("note").limit(20).null();
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20261210000020, "create_items", CreateItems),
    )
    .up()
    .await
    .expect("migrate");
}

/// `format: { with: /\A[A-Z]{3}\z/ }`
fn three_capitals(s: &str) -> bool {
    s.len() == 3 && s.chars().all(|c| c.is_ascii_uppercase())
}

/// `format: { without: /\d/ }`
fn no_digit(s: &str) -> bool {
    !s.chars().any(|c| c.is_ascii_digit())
}

/// `if: -> { status == "refund" }`
fn refunding(d: &Draft<Item>) -> bool {
    d.get(Item::status).as_deref() == Some("refund")
}

#[model]
pub struct Item {
    pub id: Id<Item>,
    #[validate(length(minimum = 3, maximum = 8))]
    pub title: String,
    #[validate(numericality(odd, greater_than = 0, less_than_or_equal_to = 500, allow_nil))]
    pub pages: Option<i32>,
    #[validate(numericality(even, other_than = 13, allow_nil))]
    pub copies: Option<i32>,
    #[validate(numericality(in_range = 1..=5, allow_nil))]
    pub rating: Option<i32>,
    #[validate(format = three_capitals, allow_nil)]
    pub code: Option<String>,
    #[validate(format = no_digit, allow_nil)]
    pub tag: Option<String>,
    #[validate(length(is = 5), allow_nil)]
    pub slug: Option<String>,
    pub status: String,
    #[validate(presence, when = refunding)]
    pub reason: Option<String>,
    #[validate(presence, on = [create, special])]
    pub note: Option<String>,
}
