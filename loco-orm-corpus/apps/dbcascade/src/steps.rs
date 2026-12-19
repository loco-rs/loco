//! Workload steps. Each returns the JSON `value` the SPEC defines.

use std::future::Future;
use std::pin::Pin;

use loco_orm::integrity::{check_all_foreign_keys_valid, disable_referential_integrity_pinned};
use loco_orm::prelude::*;
use loco_orm::raw;
use serde_json::{json, Value};

use crate::schema::*;

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

pub const ALL: &[(&str, Step)] = &[
    ("D01", |db| Box::pin(d01(db))),
    ("D02", |db| Box::pin(d02(db))),
    ("D03", |db| Box::pin(d03(db))),
    ("D04", |db| Box::pin(d04(db))),
    ("D05", |db| Box::pin(d05(db))),
    ("D06", |db| Box::pin(d06(db))),
    ("D07", |db| Box::pin(d07(db))),
    ("D08", |db| Box::pin(d08(db))),
    ("D09", |db| Box::pin(d09(db))),
];

/// `[[id, parent_id], ..]` of a child table, in id order; a NULL parent is `null`.
macro_rules! rows {
    ($model:ident, $db:expr) => {{
        let rows = $model::query()
            .order($model::id)
            .select(($model::id, $model::parent_id))
            .all()
            .await
            .unwrap();
        rows.into_iter()
            .map(|(id, parent)| {
                json!([
                    id.get().to_string().parse::<i64>().unwrap(),
                    parent_json(&parent)
                ])
            })
            .collect::<Vec<_>>()
    }};
}

fn parent_json<T: ParentRef>(p: &T) -> Value {
    p.as_value()
}

trait ParentRef {
    fn as_value(&self) -> Value;
}
impl ParentRef for Id<Parent> {
    fn as_value(&self) -> Value {
        json!(self.get().to_string().parse::<i64>().unwrap())
    }
}
impl ParentRef for Option<Id<Parent>> {
    fn as_value(&self) -> Value {
        self.as_ref().map_or(Value::Null, ParentRef::as_value)
    }
}

async fn parents(_db: &Db) -> Vec<i64> {
    Parent::query()
        .order(Parent::id)
        .select(Parent::id)
        .all()
        .await
        .unwrap()
        .into_iter()
        .map(|id: Id<Parent>| id.get().to_string().parse::<i64>().unwrap())
        .collect()
}

fn label<T>(out: Result<T>) -> String {
    out.map(|_| "ok".to_owned())
        .unwrap_or_else(|e| e.label().to_owned())
}

/// D01 ON DELETE CASCADE.
async fn d01(db: &Db) -> Value {
    Parent::filter(Parent::id.eq(Id::new(1)))
        .delete_all()
        .await
        .unwrap();
    json!({"parents": parents(db).await, "kids": rows!(KidCascade, db)})
}

/// D02 ON UPDATE CASCADE.
async fn d02(db: &Db) -> Value {
    Parent::find(2)
        .await
        .unwrap()
        .change()
        .rekey(Id::new(20))
        .update()
        .await
        .unwrap();
    json!({"parents": parents(db).await, "kids": rows!(KidCascade, db)})
}

/// D03 ON DELETE SET NULL.
async fn d03(db: &Db) -> Value {
    Parent::filter(Parent::id.eq(Id::new(3)))
        .delete_all()
        .await
        .unwrap();
    json!({"parents": parents(db).await, "kids": rows!(KidNullify, db)})
}

/// D04 RESTRICT: the class, the rows stay.
async fn d04(db: &Db) -> Value {
    let out = Parent::filter(Parent::id.eq(Id::new(4))).delete_all().await;
    json!({"delete": label(out), "parents": parents(db).await, "kids": rows!(KidRestrict, db)})
}

/// D05 NO ACTION: the class, the rows stay.
async fn d05(db: &Db) -> Value {
    let out = KidNoAction::filter(KidNoAction::id.eq(Id::new(1)))
        .delete_all()
        .await;
    let out2 = Parent::filter(Parent::id.eq(Id::new(5))).delete_all().await;
    json!({"kid_delete": label(out), "parent_delete": label(out2), "parents": parents(db).await,
           "kids": rows!(KidNoAction, db)})
}

/// D06 the model's `dependent` and a database cascade on the same relation.
async fn d06(db: &Db) -> Value {
    let p = Parent::find(5).await.unwrap();
    let out = p.destroy().await;
    json!({"delete": label(out), "parents": parents(db).await, "kids": rows!(KidBoth, db)})
}

/// D07 a deferred foreign key: the error is raised at COMMIT; fixed inside the transaction it commits.
async fn d07(db: &Db) -> Value {
    let bad = db
        .transaction::<_, (), Error>(async |tx| {
            KidDeferred::new()
                .set(KidDeferred::parent_id, Id::new(999))
                .create()
                .on(tx)
                .await?;
            Ok(())
        })
        .await;
    let fixed = db
        .transaction::<_, (), Error>(async |tx| {
            KidDeferred::new()
                .set(KidDeferred::parent_id, Id::new(77))
                .create()
                .on(tx)
                .await?;
            Parent::new()
                .set(Parent::name, "p77")
                .set(Parent::id, Id::new(77))
                .create()
                .on(tx)
                .await?;
            Ok(())
        })
        .await;
    json!({"bad": label(bad), "fixed": label(fixed), "kids": rows!(KidDeferred, db)})
}

/// D08 `disable_referential_integrity`, then `check_all_foreign_keys_valid!`.
async fn d08(db: &Db) -> Value {
    // The pinned form: the block's statements share the connection whose switch was flipped.
    let inside = disable_referential_integrity_pinned::<_, Error, _>(db, async |conn| {
        KidRestrict::new()
            .set(KidRestrict::parent_id, Id::new(555))
            .create()
            .on(conn)
            .await?;
        Ok(())
    })
    .await;
    let check = check_all_foreign_keys_valid(db).await;
    // enforcement is back
    let after = KidRestrict::new()
        .set(KidRestrict::parent_id, Id::new(556))
        .create()
        .await;
    json!({"inside": label(inside), "check": label(check), "after": label(after)})
}

/// D09 the class of an orphan insert and of a parent key change under each action.
async fn d09(_db: &Db) -> Value {
    let orphan = KidCascade::new()
        .set(KidCascade::parent_id, Id::new(888))
        .create()
        .await;
    let key_change = Parent::find(4)
        .await
        .unwrap()
        .change()
        .rekey(Id::new(104))
        .update()
        .await;
    let _ = raw::execute("SELECT 1");
    json!({"orphan": label(orphan), "restrict_key_change": label(key_change)})
}
