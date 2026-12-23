//! Workload steps P01..P09. `limit` and `offset` take `u64`; keyset pages are plain filters.

use std::cell::RefCell;
use std::future::Future;
use std::pin::Pin;

use loco_orm::prelude::*;
use loco_orm::query::{BatchOrder, InBatches};
use serde_json::{json, Value};

use crate::schema::Item;

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

macro_rules! steps {
    ($($id:literal => $f:ident),+ $(,)?) => {
        pub const ALL: &[(&str, Step)] = &[$(($id, |db| Box::pin($f(db)))),+];
    };
}

steps! {
    "P01" => p01, "P02" => p02, "P03" => p03, "P04" => p04, "P05" => p05,
    "P06" => p06, "P07" => p07, "P08" => p08, "P09" => p09,
}

fn nums(ids: Vec<Id<Item>>) -> Vec<i64> {
    ids.iter().map(|i| *i.get()).collect()
}

async fn paged(_db: &Db, limit: Option<u64>, offset: Option<u64>) -> Vec<i64> {
    let mut q = Item::query().order(Item::id);
    if let Some(l) = limit {
        q = q.limit(l);
    }
    if let Some(o) = offset {
        q = q.offset(o);
    }
    nums(q.ids().await.unwrap())
}

/// P01 offset without limit.
async fn p01(db: &Db) -> Value {
    json!({"o20": paged(db, None, Some(20)).await, "o0_len": paged(db, None, Some(0)).await.len(),
           "o24": paged(db, None, Some(24)).await, "o25": paged(db, None, Some(25)).await,
           "o30": paged(db, None, Some(30)).await})
}

/// P02 limit(0).
async fn p02(_db: &Db) -> Value {
    let r = || Item::query().order(Item::id).limit(0);
    json!({"rows": nums(r().ids().await.unwrap()), "load_size": r().all().await.unwrap().len(),
           "count": r().count().await.unwrap(), "exists": r().exists().await.unwrap(),
           "sum": Item::query().limit(0).sum(Item::grp).await.unwrap().unwrap_or(0),
           "first": Item::query().order(Item::id).limit(0).first().await.unwrap().map(|i| *i.id.get())})
}

/// P03 negative limit and offset.
async fn p03(_db: &Db) -> Value {
    json!({"n_a": "limit and offset are unsigned in Rust; Rails sends a negative one (SQLite: unlimited, PostgreSQL: error)"})
}

/// P04 limit with offset.
async fn p04(db: &Db) -> Value {
    json!({"mid": paged(db, Some(5), Some(10)).await, "partial": paged(db, Some(5), Some(22)).await,
           "past": paged(db, Some(5), Some(25)).await, "big": paged(db, Some(100), Some(0)).await.len(),
           "one": paged(db, Some(1), Some(24)).await, "limit_only": paged(db, Some(3), None).await})
}

/// P05 keyset pages.
async fn p05(_db: &Db) -> Value {
    let mut asc = Vec::new();
    let mut last = 0i64;
    loop {
        let page = nums(
            Item::filter(Item::id.gt(Id::new(last)))
                .order(Item::id)
                .limit(7)
                .ids()
                .await
                .unwrap(),
        );
        let Some(l) = page.last().copied() else { break };
        last = l;
        asc.push(page);
    }
    let mut desc = Vec::new();
    let mut last = 26i64;
    loop {
        let page = nums(
            Item::filter(Item::id.lt(Id::new(last)))
                .order(Item::id.desc())
                .limit(10)
                .ids()
                .await
                .unwrap(),
        );
        let Some(l) = page.last().copied() else { break };
        last = l;
        desc.push(page);
    }
    let mut comp: Vec<Vec<[i64; 2]>> = Vec::new();
    let mut cursor: Option<(i32, i64)> = None;
    loop {
        let mut q = Item::query().order((Item::grp, Item::id)).limit(6);
        if let Some((g, i)) = cursor {
            q = q.filter(Cond::any_of([
                Item::grp.gt(g),
                Cond::all_of([Item::grp.eq(g), Item::id.gt(Id::new(i))]),
            ]));
        }
        let rows = q.all().await.unwrap();
        let Some(l) = rows.last() else { break };
        cursor = Some((l.grp, *l.id.get()));
        comp.push(
            rows.iter()
                .map(|r| [i64::from(r.grp), *r.id.get()])
                .collect(),
        );
    }
    json!({"asc": asc, "desc": desc, "composite": comp})
}

/// P06 in_batches.
async fn p06(db: &Db) -> Value {
    async fn walk(
        db: &Db,
        q: Query<Item>,
        of: u64,
        f: impl FnOnce(InBatches<Item, Item, ()>) -> InBatches<Item, Item, ()>,
    ) -> Vec<Vec<i64>> {
        let out = RefCell::new(Vec::new());
        f(q.batch_size(of).in_batches())
            .each(async |b| {
                let ids = nums(b.relation().ids().await?);
                out.borrow_mut().push(ids);
                Ok(())
            })
            .on(db)
            .await
            .unwrap();
        out.into_inner()
    }
    let all = || Item::query();
    let loaded = {
        let mut sizes = Vec::new();
        all()
            .batch_size(10)
            .in_batches()
            .load(true)
            .each(|b| {
                sizes.push(b.rows().map_or(0, <[Item]>::len));
                async { Ok(()) }
            })
            .on(db)
            .await
            .unwrap();
        sizes
    };
    json!({"of10": walk(db, all(), 10, |b| b).await, "of25": walk(db, all(), 25, |b| b).await,
           "of30": walk(db, all(), 30, |b| b).await,
           "range": walk(db, all(), 4, |b| b.start(Id::new(8)).finish(Id::new(17))).await,
           "desc": walk(db, all(), 10, |b| b.order(BatchOrder::Desc)).await,
           "desc_range": walk(db, all(), 4, |b| b.start(Id::new(5)).finish(Id::new(14)).order(BatchOrder::Desc)).await,
           "limited": walk(db, Item::query().order(Item::id).limit(6), 4, |b| b).await,
           "filtered": walk(db, Item::filter(Item::grp.eq(1)), 3, |b| b).await,
           "loaded": loaded})
}

/// P07 find_each, each_slice, find_in_batches.
async fn p07(db: &Db) -> Value {
    let mut all = Vec::new();
    Item::query()
        .batch_size(7)
        .find_each(|r| {
            all.push(*r.id.get());
            async { Ok(()) }
        })
        .on(db)
        .await
        .unwrap();
    let slices: Vec<Vec<i64>> = all.chunks(3).map(<[i64]>::to_vec).collect();
    let mut batches = Vec::new();
    Item::query()
        .batch_size(10)
        .find_in_batches(|g| {
            batches.push(g.len());
            async { Ok(()) }
        })
        .on(db)
        .await
        .unwrap();
    let mut ranged = Vec::new();
    Item::query()
        .batch_size(2)
        .in_batches()
        .start(Id::new(5))
        .finish(Id::new(9))
        .each_record(|r| {
            ranged.push(*r.id.get());
            async { Ok(()) }
        })
        .on(db)
        .await
        .unwrap();
    let mut desc = Vec::new();
    Item::query()
        .batch_size(10)
        .in_batches()
        .order(BatchOrder::Desc)
        .each_record(|r| {
            desc.push(*r.id.get());
            async { Ok(()) }
        })
        .on(db)
        .await
        .unwrap();
    json!({"slices": slices, "batches": batches, "ranged": ranged,
           "desc_first": desc.iter().take(3).collect::<Vec<_>>(), "desc_n": desc.len()})
}

/// P08 count on a limited relation.
async fn p08(_db: &Db) -> Value {
    json!({
        "limit5": Item::query().limit(5).count().await.unwrap(),
        "limit_offset": Item::query().limit(5).offset(22).count().await.unwrap(),
        "limit0": Item::query().limit(0).count().await.unwrap(),
        "offset20": Item::query().offset(20).count().await.unwrap(),
        "offset25": Item::query().offset(25).count().await.unwrap(),
        "name": Item::query().limit(5).select(Item::name).count_values().await.unwrap(),
        "grp_distinct": Item::query().select(Item::grp).distinct().count().await.unwrap(),
        "grp_distinct_limit": Item::query().select(Item::grp).distinct().limit(3).count().await.unwrap(),
        "sum_limit": Item::query().limit(5).sum(Item::grp).await.unwrap().unwrap_or(0),
        "sum_offset": Item::query().offset(1).sum(Item::grp).await.unwrap().unwrap_or(0),
        "max_limit0": Item::query().limit(0).maximum(Item::grp).await.unwrap(),
        "max_offset": Item::query().offset(2).maximum(Item::grp).await.unwrap(),
        "avg_limit0": Item::query().limit(0).average(Item::grp).await.unwrap(),
        "avg_limit": Item::query().limit(2).average(Item::grp).await.unwrap(),
        "sum_all": Item::query().sum(Item::grp).await.unwrap().unwrap_or(0),
        "exists_off24": Item::query().offset(24).exists().await.unwrap(),
        "exists_off25": Item::query().offset(25).exists().await.unwrap(),
        "ordered_limit": Item::query().order(Item::name).limit(4).count().await.unwrap(),
    })
}

/// P09 in_batches delete_all.
async fn p09(_db: &Db) -> Value {
    let a = Item::filter(Item::id.le(Id::new(10)))
        .batch_size(4)
        .in_batches()
        .delete_all()
        .await
        .unwrap();
    let b = Item::query()
        .batch_size(5)
        .in_batches()
        .start(Id::new(21))
        .delete_all()
        .await
        .unwrap();
    let c = Item::query()
        .order(Item::id)
        .limit(2)
        .batch_size(1)
        .in_batches()
        .delete_all()
        .await
        .unwrap();
    let left = nums(Item::query().order(Item::id).ids().await.unwrap());
    json!({"first": a, "tail": b, "limited": c, "left": left})
}
