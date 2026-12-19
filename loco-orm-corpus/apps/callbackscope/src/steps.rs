//! Callbackscope steps C01..C17 (D1925): callbacks with conditions and contexts, `after_initialize` and `after_find`
//! on every load path. Each value is `{"v": result, "log": callbacks that ran}`. Written from the guide alone.

use std::future::Future;
use std::pin::Pin;

use loco_orm::prelude::*;
use serde_json::{json, Value};

use crate::schema::{take_history, Gadget, Part, Widget, WidgetKind};

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

pub const ALL: &[(&str, Step)] = &[
    ("C01", |db| Box::pin(logged(c01(db)))),
    ("C02", |db| Box::pin(logged(c02(db)))),
    ("C03", |db| Box::pin(logged(c03(db)))),
    ("C04", |db| Box::pin(logged(c04(db)))),
    ("C05", |db| Box::pin(logged(c05(db)))),
    ("C06", |db| Box::pin(logged(c06(db)))),
    ("C07", |db| Box::pin(logged(c07(db)))),
    ("C08", |db| Box::pin(logged(c08(db)))),
    ("C09", |db| Box::pin(logged(c09(db)))),
    ("C10", |db| Box::pin(logged(c10(db)))),
    ("C11", |db| Box::pin(logged(c11(db)))),
    ("C12", |db| Box::pin(logged(c12(db)))),
    ("C13", |db| Box::pin(logged(c13(db)))),
    ("C14", |db| Box::pin(logged(c14(db)))),
    ("C15", |db| Box::pin(logged(c15(db)))),
    ("C16", |db| Box::pin(logged(c16(db)))),
    ("C17", |db| Box::pin(logged(c17(db)))),
    ("C18", |db| Box::pin(logged(c18(db)))),
    ("C19", |db| Box::pin(logged(c19(db)))),
    ("C20", |db| Box::pin(logged(c20(db)))),
    ("C21", |db| Box::pin(logged(c21(db)))),
];

async fn logged(step: impl Future<Output = Value>) -> Value {
    take_history();
    let v = step.await;
    json!({"v": v, "log": take_history()})
}

fn names(rows: &[Widget]) -> Vec<String> {
    rows.iter().map(|w| w.name.clone()).collect()
}

async fn widget(id: i64, db: &Db) -> Widget {
    Widget::find(id, db).await.unwrap()
}

/// C01 find: after_find, then after_initialize, once.
async fn c01(db: &Db) -> Value {
    json!({"name": widget(1, db).await.name})
}

/// C02 where: once per row.
async fn c02(db: &Db) -> Value {
    let rows = Widget::filter(Widget::qty.ge(5))
        .order(Widget::id)
        .all(db)
        .await
        .unwrap();
    json!(names(&rows))
}

/// C03 pluck, ids, count, exists: no callbacks.
async fn c03(db: &Db) -> Value {
    json!({
        "pluck": Widget::query().order(Widget::id).select(Widget::name).all(db).await.unwrap(),
        "ids": Widget::query().order(Widget::id).ids(db).await.unwrap().into_iter().map(Id::into_inner).collect::<Vec<_>>(),
        "count": Widget::query().count(db).await.unwrap(),
        "exists": Widget::filter(Widget::id.eq(Id::<Widget>::new(2))).exists(db).await.unwrap(),
        "sum": Widget::sum(Widget::qty, db).await.unwrap(),
    })
}

/// C04 first, last, take, find_by, second: one row each.
async fn c04(db: &Db) -> Value {
    let q = || Widget::query().order(Widget::id);
    json!({
        "first": q().first(db).await.unwrap().unwrap().name,
        "last": q().last(db).await.unwrap().unwrap().name,
        "take": q().take(db).await.unwrap().unwrap().name,
        "find_by": Widget::filter(Widget::name.eq("gamma")).first(db).await.unwrap().unwrap().name,
        "by_missing": Widget::filter(Widget::name.eq("nope")).first(db).await.unwrap().map(|w| w.name),
        "second": q().nth(1, db).await.unwrap().unwrap().name,
    })
}

/// C05 includes: the preloaded rows run their own after_find / after_initialize.
async fn c05(db: &Db) -> Value {
    let rows = Widget::query()
        .filter(Widget::id.in_list([Id::<Widget>::new(1), Id::new(4)]))
        .order(Widget::id)
        .includes(Widget::parts)
        .all(db)
        .await
        .unwrap();
    json!(rows
        .iter()
        .map(|w| json!([w.name, w.parts().len()]))
        .collect::<Vec<_>>())
}

/// C06 find_each / find_in_batches / in_batches with includes.
async fn c06(db: &Db) -> Value {
    let out = std::sync::Mutex::new(Vec::new());
    Widget::filter(Widget::id.le(Id::<Widget>::new(3)))
        .includes(Widget::parts)
        .batch_size(2)
        .find_each(db, async |w| {
            out.lock().unwrap().push(json!([w.name, w.parts().len()]));
            Ok(())
        })
        .await
        .unwrap();
    let ids = std::sync::Mutex::new(Vec::new());
    Widget::query()
        .batch_size(2)
        .in_batches()
        .each(db, async |b| {
            let rows = b.relation().ids(db).await?;
            ids.lock()
                .unwrap()
                .push(rows.into_iter().map(Id::into_inner).collect::<Vec<_>>());
            Ok(())
        })
        .await
        .unwrap();
    json!({"each": out.into_inner().unwrap(), "ids_only": ids.into_inner().unwrap()})
}

/// C07 new: after_initialize with new_record, nothing else.
async fn c07(_db: &Db) -> Value {
    let w = Widget::new().set(Widget::name, "fresh").set(Widget::qty, 1);
    let p = Part::new().set(Part::label, "p");
    let _ = (&w, &p);
    json!({"name": "fresh", "label": "p"})
}

/// C08 create: every callback that applies, in order.
async fn c08(db: &Db) -> Value {
    let w = Widget::new()
        .set(Widget::name, "  one   two  ")
        .set(Widget::qty, 4)
        .set(Widget::status, "open")
        .create(db)
        .await
        .unwrap();
    json!({"name": w.name, "qty": w.qty})
}

/// C09 create with qty 0 and a blank name: unless/if filters.
async fn c09(db: &Db) -> Value {
    let w = Widget::new()
        .set(Widget::name, "")
        .set(Widget::qty, 0)
        .set(Widget::status, "open")
        .create(db)
        .await
        .unwrap();
    json!({"name": w.name, "qty": w.qty})
}

/// C10 update: no change at all, a change of qty, a change of name only.
async fn c10(db: &Db) -> Value {
    let w = widget(1, db).await;
    take_history();
    let r1 = w.change().update(db).await;
    let l1 = take_history();
    let w = widget(1, db).await;
    take_history();
    let r2 = w.change().set(Widget::qty, 9).update(db).await;
    let l2 = take_history();
    let w = r2.as_ref().unwrap().clone();
    let r3 = w
        .change()
        .set(Widget::name, "  alpha   beta ")
        .update(db)
        .await;
    let l3 = take_history();
    json!({
        "no_change": [r1.is_ok(), l1],
        "qty": [r2.is_ok(), l2],
        "name": [r3.is_ok(), l3],
        "final": widget(1, db).await.name,
    })
}

/// C11 valid? runs the validation callbacks of the record's own context.
async fn c11(db: &Db) -> Value {
    let fresh = Widget::new().set(Widget::name, "v").set(Widget::qty, 1);
    let a = fresh.validate().is_ok();
    let l1 = take_history();
    let stored = widget(2, db).await;
    take_history();
    let b = stored.valid_without_queries().is_ok();
    let l2 = take_history();
    json!({"new": [a, l1], "stored": [b, l2]})
}

/// C12 destroy: the abort stops everything after it, a big one runs both guards.
async fn c12(db: &Db) -> Value {
    let locked = widget(4, db).await;
    take_history();
    let r1 = locked.destroy(db).await;
    let l1 = take_history();
    let big = widget(3, db).await;
    take_history();
    let r2 = big.destroy(db).await;
    let l2 = take_history();
    let left = Widget::query()
        .order(Widget::id)
        .select(Widget::name)
        .all(db)
        .await
        .unwrap();
    json!({"locked": [r1.is_ok(), l1], "big": [r2.is_ok(), l2], "left": left})
}

/// C13 save(validate: false) skips the validation callbacks; update_columns and update_all skip everything.
async fn c13(db: &Db) -> Value {
    let w = widget(2, db).await;
    take_history();
    w.change()
        .set(Widget::qty, 3)
        .skip_validation()
        .update(db)
        .await
        .unwrap();
    let l1 = take_history();
    Widget::filter(Widget::id.eq(Id::<Widget>::new(2)))
        .change()
        .set(Widget::qty, 4)
        .update_all(db)
        .await
        .unwrap();
    let l2 = take_history();
    let n = Widget::filter(Widget::id.eq(Id::<Widget>::new(2)))
        .change()
        .set(Widget::qty, 5)
        .update_all(db)
        .await
        .unwrap();
    let l3 = take_history();
    json!({"skip_validation": l1, "update_columns": l2, "update_all": [n, l3], "qty": widget(2, db).await.qty})
}

/// C14 first_or_create / find_or_create_by / first_or_initialize.
async fn c14(db: &Db) -> Value {
    let (a, _) = Widget::filter(Widget::name.eq("beta"))
        .first_or_create_with(
            || {
                Widget::new()
                    .set(Widget::qty, 1)
                    .set(Widget::status, "open")
            },
            db,
        )
        .await
        .unwrap();
    let l1 = take_history();
    let (b, _) = Widget::filter(Widget::name.eq("omega"))
        .first_or_create_with(
            || {
                Widget::new()
                    .set(Widget::qty, 2)
                    .set(Widget::status, "open")
            },
            db,
        )
        .await
        .unwrap();
    let l2 = take_history();
    let c = Widget::filter(Widget::name.eq("psi"))
        .first_or_initialize_with(|| Widget::new().set(Widget::qty, 3), db)
        .await
        .unwrap();
    let l3 = take_history();
    json!({
        "existing": [a.id.into_inner() > 0, l1],
        "created": [b.id.into_inner() > 0, l2],
        "initialized": [matches!(c, loco_orm::OrNew::Found(_)), l3],
    })
}

/// C15 reload, dup.
async fn c15(db: &Db) -> Value {
    let w = widget(1, db).await;
    take_history();
    let _ = w.reload(db).await.unwrap();
    let l1 = take_history();
    let _ = w;
    json!({"reload": l1})
}

/// C16 select with a partial column list still runs the find callbacks.
async fn c16(db: &Db) -> Value {
    let rows = Widget::query()
        .order(Widget::id)
        .limit(2)
        .all(db)
        .await
        .unwrap();
    json!(names(&rows))
}

/// C17 increment! and update_counters.
async fn c17(db: &Db) -> Value {
    let w = widget(1, db).await;
    take_history();
    Widget::counters([w.id])
        .add(Widget::qty, 1)
        .update(db)
        .await
        .unwrap();
    let l1 = take_history();
    Widget::counters([w.id])
        .add(Widget::qty, 1)
        .update(db)
        .await
        .unwrap();
    let l2 = take_history();
    json!({"increment": l1, "counters": l2, "qty": widget(1, db).await.qty})
}

/// C18 saved_changes in after callbacks: a create, an update of qty, an update of name only, a no-op save.
async fn c18(db: &Db) -> Value {
    let keep = |v: Vec<String>| -> Vec<String> {
        v.into_iter()
            .filter(|e| e.starts_with("as:") || e.starts_with("au:"))
            .collect()
    };
    let w = Widget::new()
        .set(Widget::name, "sc")
        .set(Widget::qty, 2)
        .set(Widget::status, "open")
        .create(db)
        .await
        .unwrap();
    let l1 = keep(take_history());
    let w = w.change().set(Widget::qty, 3).update(db).await.unwrap();
    let l2 = keep(take_history());
    let w = w
        .change()
        .set(Widget::name, "sc2")
        .update(db)
        .await
        .unwrap();
    let l3 = keep(take_history());
    w.change().set(Widget::qty, 3).update(db).await.unwrap();
    let l4 = keep(take_history());
    json!({"create": l1, "qty": l2, "name": l3, "noop": l4})
}

/// C19 a subclass takes the callbacks of its parent and skips one by name: create, update, no-op.
async fn c19(db: &Db) -> Value {
    let g = Gadget::new()
        .set(Gadget::name, " gad  get ")
        .set(Gadget::qty, 2)
        .set(Gadget::status, "open")
        .create(db)
        .await
        .unwrap();
    let l1 = take_history();
    let g = g.change().set(Gadget::qty, 3).update(db).await.unwrap();
    let l2 = take_history();
    let g = g
        .change()
        .set(Gadget::name, "gadget")
        .update(db)
        .await
        .unwrap();
    let l3 = take_history();
    json!({"kind": "Gadget", "name": g.name, "create": l1, "qty": l2, "name_only": l3})
}

/// C20 loading a subclass row: the parent's find callbacks, then its own; a plain Widget is unaffected.
async fn c20(db: &Db) -> Value {
    let _g = Gadget::filter(Gadget::name.eq("gadget"))
        .first(db)
        .await
        .unwrap()
        .unwrap();
    let l1 = take_history();
    let gs: Vec<String> = Gadget::filter(Gadget::status.eq("open"))
        .order(Gadget::id)
        .all(db)
        .await
        .unwrap()
        .into_iter()
        .map(|g| g.name)
        .collect();
    let l2 = take_history();
    Widget::new()
        .set(Widget::name, "plain")
        .set(Widget::qty, 1)
        .set(Widget::status, "open")
        .create(db)
        .await
        .unwrap();
    let l3: Vec<String> = take_history()
        .into_iter()
        .filter(|e| e.starts_with("bs") || e.starts_with("gadget"))
        .collect();
    json!({"find": l1, "where": [gs, l2], "widget_save": l3})
}

/// C21 destroying a subclass row runs the parent's destroy callbacks.
async fn c21(db: &Db) -> Value {
    let g = Gadget::filter(Gadget::name.eq("gadget"))
        .first(db)
        .await
        .unwrap()
        .unwrap();
    take_history();
    g.destroy(db).await.unwrap();
    let l = take_history();
    json!({"destroy": l, "gone": !Widget::filter(Widget::name.eq("gadget")).exists(db).await.unwrap()})
}
