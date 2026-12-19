//! Validationsx2 steps V01..V10. Every attempt prints ok / details / full messages in the order added.

use std::future::Future;
use std::pin::Pin;

use loco_orm::error::ValidationErrors;
use loco_orm::prelude::*;
use serde_json::{json, Value};

use crate::schema::{Item, ItemContext};

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

pub const ALL: &[(&str, Step)] = &[
    ("V01", |db| Box::pin(v01(db))),
    ("V02", |db| Box::pin(v02(db))),
    ("V03", |db| Box::pin(v03(db))),
    ("V04", |db| Box::pin(v04(db))),
    ("V05", |db| Box::pin(v05(db))),
    ("V06", |db| Box::pin(v06(db))),
    ("V07", |db| Box::pin(v07(db))),
    ("V08", |db| Box::pin(v08(db))),
    ("V09", |db| Box::pin(v09(db))),
    ("V10", |db| Box::pin(v10(db))),
];

fn errs(e: &ValidationErrors) -> Value {
    json!({"ok": false,
           "details": e.details().map(|(a, k, _)| json!([a, k.code()])).collect::<Vec<_>>(),
           "full": e.full_messages()})
}

fn outcome<T>(r: &Result<T, Error>) -> Value {
    match r {
        Ok(_) => json!({"ok": true}),
        Err(Error::Validation(e)) => errs(e),
        Err(other) => json!({"ok": false, "error": other.label()}),
    }
}

/// The attributes of an item to try; a step overrides fields.
#[derive(Clone)]
struct S {
    title: String,
    pages: Option<i32>,
    copies: Option<i32>,
    rating: Option<i32>,
    code: Option<String>,
    tag: Option<String>,
    slug: Option<String>,
    status: String,
    reason: Option<String>,
    note: Option<String>,
    ctx: Option<ItemContext>,
}

macro_rules! setter {
    ($($f:ident: $t:ty),*) => {$(fn $f(mut self, v: impl Into<$t>) -> Self { self.$f = v.into(); self })*};
}

impl S {
    /// An item that passes every rule.
    fn ok() -> Self {
        Self {
            title: "fine".into(),
            pages: None,
            copies: None,
            rating: None,
            code: None,
            tag: None,
            slug: None,
            status: "ok".into(),
            reason: None,
            note: Some("n".into()),
            ctx: None,
        }
    }
    setter!(title: String, pages: Option<i32>, copies: Option<i32>, rating: Option<i32>, code: Option<String>,
            tag: Option<String>, slug: Option<String>, status: String, reason: Option<String>, note: Option<String>);
    fn context(mut self, c: ItemContext) -> Self {
        self.ctx = Some(c);
        self
    }
    async fn validate(self, db: &Db) -> Result<(), Error> {
        let b = Item::new()
            .set(Item::title, self.title)
            .set(Item::pages, self.pages)
            .set(Item::copies, self.copies)
            .set(Item::rating, self.rating)
            .set(Item::code, self.code)
            .set(Item::tag, self.tag)
            .set(Item::slug, self.slug)
            .set(Item::status, self.status)
            .set(Item::reason, self.reason)
            .set(Item::note, self.note);
        match self.ctx {
            Some(c) => b.context(c).validate_with(db).await,
            None => b.validate_with(db).await,
        }
    }
}

async fn each<T: Clone + serde::Serialize>(
    db: &Db,
    values: &[T],
    make: impl Fn(S, T) -> S,
) -> Value {
    let mut out = vec![];
    for v in values {
        out.push(json!([
            v,
            outcome(&make(S::ok(), v.clone()).validate(db).await)
        ]));
    }
    json!(out)
}

/// V01 `length: { minimum: 3, maximum: 8 }` and its two messages.
async fn v01(db: &Db) -> Value {
    each(
        db,
        &["ab", "abc", "abcdefgh", "abcdefghi", ""].map(String::from),
        |s, v| s.title(v),
    )
    .await
}

/// V02 `length: { is: 5 }`, allowing nothing but nil.
async fn v02(db: &Db) -> Value {
    each(
        db,
        &[None, Some("abcd"), Some("abcde"), Some("abcdef")].map(|o| o.map(String::from)),
        |s, v| s.slug(v),
    )
    .await
}

/// V03 numericality `odd`, `greater_than`, `less_than_or_equal_to`: which errors, in which order.
async fn v03(db: &Db) -> Value {
    each(
        db,
        &[
            None,
            Some(4),
            Some(5),
            Some(-1),
            Some(0),
            Some(500),
            Some(501),
            Some(502),
        ],
        |s, v| s.pages(v),
    )
    .await
}

/// V04 numericality `even` and `other_than`.
async fn v04(db: &Db) -> Value {
    each(
        db,
        &[None, Some(3), Some(13), Some(14), Some(0), Some(-2)],
        |s, v| s.copies(v),
    )
    .await
}

/// V05 the bounds of `numericality: { in: 1..5 }`.
async fn v05(db: &Db) -> Value {
    each(db, &[None, Some(0), Some(1), Some(5), Some(6)], |s, v| {
        s.rating(v)
    })
    .await
}

/// V06 `format: { with: .. }`.
async fn v06(db: &Db) -> Value {
    each(
        db,
        &["ABC", "abc", "ABCD", "AB", "A1C"].map(|c| Some(c.to_owned())),
        |s, v| s.code(v),
    )
    .await
}

/// V07 `format: { without: .. }`.
async fn v07(db: &Db) -> Value {
    each(
        db,
        &["plain", "has1digit", "9", ""].map(|c| Some(c.to_owned())),
        |s, v| s.tag(v),
    )
    .await
}

/// V08 `presence: true, if: -> { status == "refund" }`.
async fn v08(db: &Db) -> Value {
    json!({"refund_no_reason": outcome(&S::ok().status("refund").validate(db).await),
           "refund_reason": outcome(&S::ok().status("refund").reason(Some("late".to_owned())).validate(db).await),
           "ok_no_reason": outcome(&S::ok().validate(db).await),
           "ok_blank_reason": outcome(&S::ok().reason(Some("  ".to_owned())).validate(db).await)})
}

/// V09 `presence: true, on: [:create, :special]`: the default context of a new record, a custom one, an update.
async fn v09(db: &Db) -> Value {
    let stored = Item::find(Id::<Item>::new(1), db).await.unwrap();
    let update = outcome(
        &stored
            .clone()
            .change()
            .set(Item::title, "updated")
            .update(db)
            .await
            .map(|_| ()),
    );
    let update_clear = outcome(
        &stored
            .change()
            .set(Item::note, None::<String>)
            .update(db)
            .await
            .map(|_| ()),
    );
    json!({"create_no_note": outcome(&S::ok().note(None::<String>).validate(db).await),
           "special_no_note": outcome(&S::ok().note(None::<String>).context(ItemContext::Special).validate(db).await),
           "special_note": outcome(&S::ok().context(ItemContext::Special).validate(db).await),
           "update": update, "update_clear_note": update_clear})
}

/// V10 several failures at once: the order of the errors, field by field.
async fn v10(db: &Db) -> Value {
    json!(outcome(
        &S::ok()
            .title("a")
            .pages(Some(2))
            .copies(Some(13))
            .rating(Some(9))
            .code(Some("x".to_owned()))
            .tag(Some("1".to_owned()))
            .slug(Some("toolong".to_owned()))
            .status("refund")
            .note(None::<String>)
            .validate(db)
            .await
    ))
}
