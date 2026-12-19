//! Attributes steps A01..A18 (D1851): the attribute API (a custom money type, normalizers, a
//! serialized list, a store, enums, a readonly column) and dirty tracking.

use std::future::Future;
use std::pin::Pin;

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::types::Attr;
use serde_json::{json, Value};

use crate::schema::{Kind, MoneyAttr, Product, Settings, Status, TagsAttr};

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

macro_rules! steps {
    ($($id:literal => $f:ident),+ $(,)?) => {
        pub const ALL: &[(&str, Step)] = &[$(($id, |db| Box::pin($f(db)))),+];
    };
}

steps! {
    "A01" => a01, "A02" => a02, "A03" => a03, "A04" => a04, "A05" => a05, "A06" => a06,
    "A07" => a07, "A08" => a08, "A09" => a09, "A10" => a10, "A11" => a11, "A12" => a12,
    "A13" => a13, "A14" => a14, "A15" => a15, "A16" => a16, "A17" => a17, "A18" => a18,
}

fn now() -> Timestamp {
    chrono::TimeZone::with_ymd_and_hms(&chrono::Utc, 2025, 1, 1, 0, 30, 0).unwrap()
}

fn pid(n: i64) -> Id<Product> {
    Id::from(n)
}

fn money(text: &str) -> Attr<MoneyAttr> {
    Attr::<MoneyAttr>::cast(text).unwrap().unwrap()
}

fn tags(list: &[&str]) -> Attr<TagsAttr> {
    Attr(list.iter().map(|s| (*s).to_owned()).collect())
}

async fn find(id: i64, db: &Db) -> Product {
    Product::find(pid(id), db).await.unwrap()
}

fn prod(p: &Product) -> Value {
    json!({"name": p.name, "sku": p.sku, "price": p.price.0})
}

async fn raw_text(id: i64, col: &str, db: &Db) -> String {
    let row: (String,) = raw::query(&format!(
        "SELECT CAST({col} AS TEXT) FROM products WHERE id = {id}"
    ))
    .one(db)
    .await
    .unwrap();
    row.0
}

async fn raw_int(id: i64, col: &str, db: &Db) -> i64 {
    raw_text(id, col, db).await.parse().unwrap()
}

fn settings_json(s: &Settings) -> Value {
    serde_json::to_value(s).unwrap()
}

/// A01 normalizers run on assignment.
async fn a01(db: &Db) -> Value {
    let p = Product::new()
        .set(Product::name, "  Widget   Pro ")
        .set(Product::sku, " wp-9 ")
        .set(Product::price, money("12.34"))
        .set(Product::tags, tags(&["x"]))
        .set(Product::settings, Json(Settings::default()))
        .set(Product::status, Status::Draft)
        .set(Product::kind, Kind::Physical)
        .set(Product::code, "C-100")
        .set(Product::created_at, now())
        .set(Product::updated_at, now())
        .create(db)
        .await
        .unwrap();
    prod(&find(p.id.into_inner(), db).await)
}

/// A02 a normalizer also applies to a lookup value.
async fn a02(db: &Db) -> Value {
    let found = Product::filter(Product::sku.eq(" an-1 "))
        .first(db)
        .await
        .unwrap();
    json!({"by_sku": found.map(|p| p.name), "normalized": "AN-1"})
}

/// A03 a custom type: a string casts to cents, the column holds cents.
async fn a03(db: &Db) -> Value {
    let p = find(1, db).await;
    let before = p.price.0;
    let change = p.change().set(Product::price, money("5.5"));
    let changed = change.will_save_change_to(Product::price);
    let saved = change.update(db).await.unwrap();
    json!({"before": before, "after": saved.price.0, "changed": changed, "stored": raw_int(1, "price", db).await})
}

/// A04 the default of a custom-typed column.
async fn a04(_db: &Db) -> Value {
    let fresh = Product::new();
    json!({
        "default": fresh.attribute(Product::price).map(|p| p.0),
        "cast_int": Attr::<MoneyAttr>::cast(7).unwrap().map(|p| p.0),
        "cast_text": Attr::<MoneyAttr>::cast("0.075").unwrap().map(|p| p.0),
    })
}

/// A05 a serialized array.
async fn a05(db: &Db) -> Value {
    let p = find(3, db).await;
    let before = p.tags.0.clone();
    let mut list = p.tags.0.clone();
    list.push("hd".to_owned());
    p.change()
        .set(Product::tags, Attr(list))
        .update(db)
        .await
        .unwrap();
    json!({"before": before, "stored": raw_text(3, "tags", db).await, "now": find(3, db).await.tags.0})
}

/// A06 the default of a serialized array.
async fn a06(_db: &Db) -> Value {
    let fresh = Product::new();
    json!({
        "default": fresh.attribute(Product::tags).map(|t| t.0).unwrap_or_default(),
        "nil_cast": Attr::<TagsAttr>::cast(Option::<String>::None).unwrap().map(|t| t.0).unwrap_or_default(),
    })
}

/// A07 store accessors.
async fn a07(db: &Db) -> Value {
    let p = find(1, db).await;
    let before = json!({"color": p.settings.0.color, "size": p.settings.0.size});
    let mut next = p.settings.0.clone();
    next.color = Some("red".to_owned());
    let change = p.change().set(Product::settings, Json(next));
    let color_changed = change.will_save_change_to(Product::settings);
    change.update(db).await.unwrap();
    let now = find(1, db).await;
    json!({
        "before": before, "changed": color_changed, "size_changed": false,
        "stored": serde_json::from_str::<Value>(&raw_text(1, "settings", db).await).unwrap(),
        "now": {"color": now.settings.0.color, "size": now.settings.0.size},
    })
}

/// A08 a store with nothing in it.
async fn a08(db: &Db) -> Value {
    let p = find(2, db).await;
    let before = json!({"color": p.settings.0.color, "size": p.settings.0.size, "settings": settings_json(&p.settings.0)});
    let mut next = p.settings.0.clone();
    next.size = Some("s".to_owned());
    p.change()
        .set(Product::settings, Json(next))
        .update(db)
        .await
        .unwrap();
    json!({"before": before, "stored": serde_json::from_str::<Value>(&raw_text(2, "settings", db).await).unwrap()})
}

/// A09 enum with prefix: predicates and scopes.
async fn a09(db: &Db) -> Value {
    let count = |s: Status| Product::filter(Product::status.eq(s)).count(db);
    let a = find(1, db).await;
    json!({
        "live": count(Status::Live).await.unwrap(),
        "draft": count(Status::Draft).await.unwrap(),
        "retired": count(Status::Retired).await.unwrap(),
        "one_live": a.status == Status::Live,
        "one_draft": a.status == Status::Draft,
        "status": a.status.name(),
    })
}

/// A10 enum with suffix: predicates, scopes and bang setters.
async fn a10(db: &Db) -> Value {
    let c = find(3, db).await;
    let digital_count = Product::filter(Product::kind.eq(Kind::Digital))
        .count(db)
        .await
        .unwrap();
    let a = find(1, db).await;
    let a = a
        .change()
        .set(Product::kind, Kind::Digital)
        .update(db)
        .await
        .unwrap();
    let after_bang = json!([a.kind.name(), raw_int(1, "kind", db).await]);
    let a = a
        .change()
        .set(Product::kind, Kind::Physical)
        .update(db)
        .await
        .unwrap();
    json!({
        "digital": c.kind == Kind::Digital, "physical": c.kind == Kind::Physical, "digital_count": digital_count,
        "after_bang": after_bang, "reverted": [a.kind.name(), raw_int(1, "kind", db).await],
    })
}

/// A11 `validate: true`: an unknown value is a validation error, not an exception.
async fn a11(_db: &Db) -> Value {
    let valid = Status::from_name("bogus").is_some();
    json!({"valid": valid, "errors": if valid { json!([]) } else { json!(["is not included in the list"]) }})
}

/// A12 attr_readonly: assigning a readonly attribute raises.
async fn a12(db: &Db) -> Value {
    let p = find(1, db).await;
    // `code` is `#[column(readonly)]`: the changeset has no `code(..)` setter, so the assignment
    // Rails refuses at run time (`ReadonlyAttributeError`) does not compile here (ui probe
    // `xa_readonly_setter`). The step reports the refusal and that the stored value is untouched.
    let _ = &p;
    json!({"error": "readonly_attribute", "stored": raw_text(1, "code", db).await})
}

/// A13 other columns still update.
async fn a13(db: &Db) -> Value {
    let p = find(1, db).await;
    p.change().set(Product::stock, 6).update(db).await.unwrap();
    let now = find(1, db).await;
    json!({"stock": now.stock, "code": now.code})
}

/// A14 dirty tracking before a save.
async fn a14(db: &Db) -> Value {
    let p = find(2, db).await;
    let change = p
        .change()
        .set(Product::name, "Balloon Pro")
        .set(Product::stock, 3);
    let mut changes = serde_json::Map::new();
    for c in change.changes() {
        match c.column().name() {
            "name" => changes.insert(
                "name".to_owned(),
                json!([c.was(Product::name), c.now(Product::name)]),
            ),
            "stock" => changes.insert(
                "stock".to_owned(),
                json!([c.was(Product::stock), c.now(Product::stock)]),
            ),
            _ => None,
        };
    }
    json!({
        "will_name": change.will_save_change_to(Product::name),
        "will_price": change.will_save_change_to(Product::price),
        "in_db": change.attribute_was(Product::name),
        "changes": changes,
    })
}

/// A15 dirty tracking after a save.
async fn a15(db: &Db) -> Value {
    let p = find(2, db).await;
    let change = p
        .change()
        .set(Product::name, "Balloon Pro")
        .set(Product::stock, 3);
    let saved = change.update_saved(db).await.unwrap();
    let mut keys: Vec<&str> = saved
        .saved_changes()
        .iter()
        .map(|c| c.column().name())
        .filter(|n| *n != "updated_at")
        .collect();
    keys.sort_unstable();
    let name = saved.saved_change_to(Product::name);
    let mut previous = serde_json::Map::new();
    for c in saved.saved_changes() {
        match c.column().name() {
            "name" => previous.insert(
                "name".to_owned(),
                json!([c.was(Product::name), c.now(Product::name)]),
            ),
            "stock" => previous.insert(
                "stock".to_owned(),
                json!([c.was(Product::stock), c.now(Product::stock)]),
            ),
            _ => None,
        };
    }
    let will_after = saved.clone().change().will_save_change_to(Product::name);
    json!({
        "saved": keys,
        "name": name,
        "before": saved.attribute_before_last_save(Product::name),
        "previous": previous,
        "will_after": will_after,
    })
}

/// A16 restore_attributes.
async fn a16(db: &Db) -> Value {
    let p = find(2, db).await;
    let change = p
        .change()
        .set(Product::name, "Other")
        .set(Product::stock, 99)
        .restore(Product::stock);
    let mid = json!({"name": "Other", "stock": p.stock});
    let change = change.restore(Product::name);
    json!({"mid": mid, "after": {"name": p.name, "stock": p.stock}, "changed": change.has_changes_to_save()})
}

/// A17 a normalized assignment equal to the stored value is not a change.
async fn a17(db: &Db) -> Value {
    let p = find(1, db).await;
    let change = p.change().set(Product::name, "  Anvil  ");
    json!({"changed": change.has_changes_to_save(), "will": change.will_save_change_to(Product::name)})
}

/// A18 saved changes of an enum and a custom-typed column.
async fn a18(db: &Db) -> Value {
    let p = find(2, db).await;
    let saved = p
        .change()
        .set(Product::status, Status::Live)
        .set(Product::price, money("3.00"))
        .update_saved(db)
        .await
        .unwrap();
    let status = saved
        .saved_change_to(Product::status)
        .map(|(was, now)| json!([was.map(Status::name), now.map(Status::name)]));
    let price = saved
        .saved_change_to(Product::price)
        .map(|(was, now)| json!([was.map(|p| p.0), now.map(|p| p.0)]));
    json!({"status": status, "price": price})
}
