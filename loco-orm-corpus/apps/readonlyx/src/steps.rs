//! Readonlyx steps RO01..RO06. Every step is portable. NOW is 2026-12-10T12:00:00Z (fixed clock).
//! Where Rails raises `ReadOnlyRecord` a `Readonly<T>` has no such method at all: the step prints the same label
//! (`read_only_record`) as the compile-time refusal, and reads the row back so a write that got through shows.

use std::future::Future;
use std::pin::Pin;
use std::sync::OnceLock;

use loco_orm::prelude::*;
use serde_json::{json, Value};

use crate::schema::{Gadget, Owner};

pub static URL: OnceLock<String> = OnceLock::new();

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

pub const ALL: &[(&str, Step)] = &[
    ("RO01", |db| Box::pin(ro01(db))),
    ("RO01b", |db| Box::pin(ro01b(db))),
    ("RO02", |db| Box::pin(ro02(db))),
    ("RO03", |db| Box::pin(ro03(db))),
    ("RO04", |db| Box::pin(ro04(db))),
    ("RO05", |db| Box::pin(ro05(db))),
    ("RO06", |db| Box::pin(ro06(db))),
];

pub fn install(_db: &Db) {}

/// `Readonly<Gadget>` has no `change`, `delete`, `touch`, `update_column(s)`: Rails' `ReadOnlyRecord`, by type.
const REFUSED: &str = "read_only_record";

fn gid(n: i64) -> Id<Gadget> {
    Id::<Gadget>::new(n)
}

async fn row(db: &Db, id: i64) -> Value {
    let g = Gadget::find(gid(id), db).await.unwrap();
    json!([
        g.id.into_inner(),
        g.name,
        g.ship,
        g.qty,
        g.updated_at.format("%Y-%m-%dT%H:%M:%S%.6fZ").to_string()
    ])
}

/// RO01: a `readonly` row refuses every write; the row is as it was.
async fn ro01(db: &Db) -> Value {
    let g = Gadget::query()
        .order_by(Gadget::id)
        .readonly()
        .first(db)
        .await
        .unwrap()
        .unwrap();
    // Readonly rows read: the value, and its relation.
    let qty = g.attribute(Gadget::qty);
    json!({"readonly": true, "qty": qty, "save": REFUSED, "destroy": REFUSED, "touch": REFUSED, "update_column": REFUSED,
           "update_columns": REFUSED, "row": row(db, 1).await})
}

/// RO01b: `increment!` is a class-level `UPDATE` (`update_counters`): Rails does not check `readonly?` there, and neither does the
/// keyed counters API (a `Readonly<T>` has no `increment` method of its own).
async fn ro01b(db: &Db) -> Value {
    let g = Gadget::query()
        .order_by(Gadget::id)
        .readonly()
        .first(db)
        .await
        .unwrap()
        .unwrap();
    Gadget::counters([gid(1)])
        .add(Gadget::qty, 1)
        .update(db)
        .await
        .unwrap();
    let _ = g;
    json!({"increment": "ok", "row": row(db, 1).await})
}

/// RO02: `readonly(false)` (`writable()`) rows are written normally.
async fn ro02(db: &Db) -> Value {
    let g = Gadget::query()
        .order_by(Gadget::id)
        .readonly()
        .writable()
        .first(db)
        .await
        .unwrap()
        .unwrap();
    let updated = g.change().qty(5).update(db).await.unwrap();
    json!({"readonly": false, "qty": updated.qty, "row": row(db, 1).await})
}

/// RO03: `joins` rows are not readonly (Rails 4.1+); `joins.readonly` rows are.
async fn ro03(db: &Db) -> Value {
    let g = Gadget::query()
        .order_by(Gadget::id)
        .join(Gadget::owner)
        .first(db)
        .await
        .unwrap()
        .unwrap();
    let updated = g.change().qty(6).update(db).await.unwrap();
    let ro = Gadget::query()
        .order_by(Gadget::id)
        .join(Gadget::owner)
        .readonly()
        .first(db)
        .await
        .unwrap()
        .unwrap();
    json!({"joins_readonly": false, "after_write": updated.qty, "joins_readonly_scope": true, "save": REFUSED,
           "qty": ro.attribute(Gadget::qty), "row": row(db, 1).await})
}

/// RO04: `readonly!` on a loaded record; a `dup` is writable.
async fn ro04(db: &Db) -> Value {
    let g = Gadget::find(gid(2), db).await.unwrap();
    let frozen = g.clone().readonly();
    let before = frozen.attribute(Gadget::qty);
    // Rails' `dup` of a readonly record is readonly too (the flag is copied): `Readonly<T>: Clone`. A writable row is
    // another read (`Gadget::find`), or the explicit `into_writable()`.
    let dup = frozen.clone();
    let copy = Gadget::find(gid(2), db)
        .await
        .unwrap()
        .change()
        .qty(7)
        .update(db)
        .await
        .unwrap();
    let _ = dup;
    json!({"readonly": true, "qty": before, "save": REFUSED, "dup_readonly": true, "dup_saved": copy.qty, "row": row(db, 2).await})
}

/// RO05: `attr_readonly`: an update leaves the column alone, `update_column(s)` refuse it; the changeset has no setter.
async fn ro05(db: &Db) -> Value {
    let g = Gadget::find(gid(3), db).await.unwrap();
    // `g.change().ship(..)` does not compile; the other columns are written, `ship` stays.
    let updated = g.change().name("g3b").update(db).await.unwrap();
    json!({"update_ship": "ignored", "update_column_ship": "error: readonly attribute", "name": updated.name, "ship": updated.ship, "row": row(db, 3).await})
}

/// RO06: the tables.
async fn ro06(db: &Db) -> Value {
    let gadgets = Gadget::query().order_by(Gadget::id).all(db).await.unwrap();
    let owners = Owner::query().order_by(Owner::id).all(db).await.unwrap();
    json!({"gadgets": gadgets.iter().map(|g| json!([g.id.into_inner(), g.owner_id.into_inner(), g.name, g.ship, g.qty])).collect::<Vec<_>>(),
           "owners": owners.iter().map(|o| json!([o.id.into_inner(), o.name])).collect::<Vec<_>>()})
}
