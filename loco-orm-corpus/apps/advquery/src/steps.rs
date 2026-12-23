//! Advquery steps Q01..Q18 (D1862): common table expressions (plain and recursive), subqueries in
//! where and from, grouped counts over several columns, having, pluck / pick / ids, batches (order,
//! cursor, start / finish) and the shape of explain.

use std::cell::RefCell;
use std::future::Future;
use std::pin::Pin;

use loco_orm::prelude::*;
use loco_orm::sql::*;
use loco_orm::{BatchOrder, Select};
use serde_json::{json, Value};

use crate::schema::{Dept, Employee, Rich, Tree};

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

macro_rules! steps {
    ($($id:literal => $f:ident),+ $(,)?) => {
        pub const ALL: &[(&str, Step)] = &[$(($id, |db| Box::pin($f(db)))),+];
    };
}

steps! {
    "Q01" => q01, "Q02" => q02, "Q03" => q03, "Q04" => q04, "Q05" => q05, "Q06" => q06,
    "Q07" => q07, "Q08" => q08, "Q09" => q09, "Q10" => q10, "Q11" => q11, "Q12" => q12,
    "Q13" => q13, "Q14" => q14, "Q15" => q15, "Q16" => q16, "Q17" => q17, "Q18" => q18,
}

fn eid(n: i64) -> Id<Employee> {
    Id::from(n)
}

fn nums(ids: Vec<Id<Employee>>) -> Vec<i64> {
    ids.into_iter().map(Id::into_inner).collect()
}

/// Q01 a common table expression joined to the model.
async fn q01(_db: &Db) -> Value {
    let rich = Query::<Rich>::cte(Employee::filter(Employee::salary.ge(100)).select(Employee::id));
    let ids: Vec<Id<Employee>> = Employee::query()
        .with_cte(&rich)
        .join_on::<Rich, _, _>(Rich::id.eq(Employee::id))
        .order(Employee::id)
        .select(Employee::id)
        .all()
        .await
        .unwrap();
    json!(nums(ids))
}

/// Q02 subqueries in where: IN and NOT IN.
async fn q02(_db: &Db) -> Value {
    let eng = || Dept::filter(Dept::name.eq("eng")).select(Dept::id);
    let list = |q: Query<Employee>| async move {
        nums(
            q.order(Employee::id)
                .select(Employee::id)
                .all()
                .await
                .unwrap(),
        )
    };
    json!({
        "in": list(Employee::filter(Employee::dept_id.in_query(eng()))).await,
        "not_in": list(Employee::filter(Employee::dept_id.not_in_query(eng()))).await,
    })
}

/// Q03 a subquery in from, then grouped.
async fn q03(_db: &Db) -> Value {
    let inner = Employee::filter(Employee::active.eq(true));
    let rel = || Employee::query().from_query(inner.clone());
    let sums: Vec<(Id<Dept>, Option<i64>)> = rel()
        .group(Employee::dept_id)
        .order(Employee::dept_id)
        .select((Employee::dept_id, sum(Employee::salary)))
        .all()
        .await
        .unwrap();
    json!({
        "sum": sums.into_iter().map(|(d, s)| json!([d.into_inner(), s])).collect::<Vec<_>>(),
        "count": rel().count().await.unwrap(),
    })
}

fn tree_walk(anchor: Select<Employee, (Id<Employee>, i32)>) -> Query<Tree> {
    Query::<Tree>::recursive_cte(anchor, |t| {
        t.join_on::<Employee, _, _>(Employee::manager_id.eq(Tree::id))
            .select((Employee::id, Tree::depth + 1))
    })
}

async fn tree_rows(q: Query<Tree>, _db: &Db) -> Value {
    let rows: Vec<(Id<Employee>, i32)> = q
        .order((Tree::depth, Tree::id))
        .select((Tree::id, Tree::depth))
        .all()
        .await
        .unwrap();
    json!(rows
        .into_iter()
        .map(|(i, d)| json!([i.into_inner(), d]))
        .collect::<Vec<_>>())
}

/// Q04 a recursive CTE: the management tree with depths.
async fn q04(db: &Db) -> Value {
    let anchor = Employee::filter(Employee::manager_id.is_null()).select((Employee::id, val(0i32)));
    tree_rows(tree_walk(anchor), db).await
}

/// Q05 a recursive CTE from one node: the subtree of employee 2.
async fn q05(db: &Db) -> Value {
    let anchor = Employee::filter(Employee::id.eq(eid(2))).select((Employee::id, val(0i32)));
    tree_rows(tree_walk(anchor), db).await
}

fn pair_rows<A: serde::Serialize>(rows: Vec<(A, String, i64)>) -> Value {
    let mut out: Vec<Value> = rows.into_iter().map(|(a, b, n)| json!([a, b, n])).collect();
    out.sort_by_key(ToString::to_string);
    json!(out)
}

/// Q06 group by two columns, count.
async fn q06(_db: &Db) -> Value {
    let rows: Vec<(Id<Dept>, String, i64)> = Employee::query()
        .group((Employee::dept_id, Employee::role))
        .select((Employee::dept_id, Employee::role, count()))
        .all()
        .await
        .unwrap();
    pair_rows(
        rows.into_iter()
            .map(|(d, r, n)| (d.into_inner(), r, n))
            .collect(),
    )
}

/// Q07 having over a grouped count.
async fn q07(_db: &Db) -> Value {
    let rows: Vec<(Id<Dept>, String, i64)> = Employee::query()
        .group((Employee::dept_id, Employee::role))
        .having(count().gt(1))
        .select((Employee::dept_id, Employee::role, count()))
        .all()
        .await
        .unwrap();
    pair_rows(
        rows.into_iter()
            .map(|(d, r, n)| (d.into_inner(), r, n))
            .collect(),
    )
}

/// Q08 grouped aggregates.
async fn q08(_db: &Db) -> Value {
    let agg = |rows: Vec<(Id<Dept>, Option<i64>)>| {
        let mut v: Vec<Value> = rows
            .into_iter()
            .map(|(d, n)| json!([d.into_inner(), n]))
            .collect();
        v.sort_by_key(ToString::to_string);
        json!(v)
    };
    let sums: Vec<(Id<Dept>, Option<i64>)> = Employee::query()
        .group(Employee::dept_id)
        .select((Employee::dept_id, sum(Employee::salary)))
        .all()
        .await
        .unwrap();
    let maxes: Vec<(Id<Dept>, Option<i32>)> = Employee::query()
        .group(Employee::dept_id)
        .select((Employee::dept_id, max(Employee::salary)))
        .all()
        .await
        .unwrap();
    let mins: Vec<(Id<Dept>, Option<i32>)> = Employee::query()
        .group(Employee::dept_id)
        .select((Employee::dept_id, min(Employee::salary)))
        .all()
        .await
        .unwrap();
    let by_active: Vec<(Id<Dept>, bool, i64)> = Employee::query()
        .group((Employee::dept_id, Employee::active))
        .select((Employee::dept_id, Employee::active, count()))
        .all()
        .await
        .unwrap();
    let mut by_active: Vec<Value> = by_active
        .into_iter()
        .map(|(d, a, n)| json!([d.into_inner(), a, n]))
        .collect();
    by_active.sort_by_key(ToString::to_string);
    json!({
        "sum": agg(sums),
        "max": agg(maxes.into_iter().map(|(d, n)| (d, n.map(i64::from))).collect()),
        "min": agg(mins.into_iter().map(|(d, n)| (d, n.map(i64::from))).collect()),
        "by_active": by_active,
    })
}

/// Q09 pluck of several columns.
async fn q09(_db: &Db) -> Value {
    let rows: Vec<(String, i32)> = Employee::filter(Employee::active.eq(true))
        .order(Employee::id)
        .select((Employee::name, Employee::salary))
        .limit(5)
        .all()
        .await
        .unwrap();
    json!(rows)
}

/// Q10 pick and ids.
async fn q10(_db: &Db) -> Value {
    let pick = Employee::query()
        .order(Employee::id)
        .select(Employee::name)
        .first()
        .await
        .unwrap();
    let pick2 = Employee::query()
        .order(Employee::salary.desc())
        .select((Employee::name, Employee::salary))
        .first()
        .await
        .unwrap();
    let ids = Employee::filter(Employee::dept_id.eq(Id::from(1)))
        .order(Employee::id)
        .ids()
        .await
        .unwrap();
    let none = Employee::filter(Employee::id.eq(eid(0)))
        .select(Employee::name)
        .first()
        .await
        .unwrap();
    json!({"pick": pick, "pick2": pick2, "ids": nums(ids), "none": none})
}

/// Q11 distinct pluck.
async fn q11(_db: &Db) -> Value {
    let roles: Vec<String> = Employee::query()
        .select(Employee::role)
        .distinct()
        .order(Employee::role)
        .all()
        .await
        .unwrap();
    json!(roles)
}

async fn batch_ids(batches: Vec<Vec<Employee>>) -> Vec<Vec<i64>> {
    batches
        .into_iter()
        .map(|b| b.into_iter().map(|e| e.id.into_inner()).collect())
        .collect()
}

/// Q12 find_each and find_in_batches in key order.
async fn q12(db: &Db) -> Value {
    let mut ids = Vec::new();
    Employee::query()
        .batch_size(5)
        .find_each(|e: Employee| {
            ids.push(e.id.into_inner());
            async { Ok(()) }
        })
        .on(db)
        .await
        .unwrap();
    let mut batches = Vec::new();
    Employee::query()
        .batch_size(5)
        .find_in_batches(|b: Vec<Employee>| {
            batches.push(b);
            async { Ok(()) }
        })
        .on(db)
        .await
        .unwrap();
    json!({"each": ids, "batches": batch_ids(batches).await})
}

/// Q13 descending batches.
async fn q13(db: &Db) -> Value {
    let batches = RefCell::new(Vec::<Vec<Employee>>::new());
    Employee::query()
        .batch_size(5)
        .in_batches()
        .load(true)
        .order(BatchOrder::Desc)
        .each(async |b| {
            let rows = b.all().await?;
            batches.borrow_mut().push(rows);
            Ok(())
        })
        .on(db)
        .await
        .unwrap();
    json!(batch_ids(batches.into_inner()).await)
}

/// Q14 a custom cursor.
async fn q14(db: &Db) -> Value {
    let batches = RefCell::new(Vec::<Vec<Employee>>::new());
    Employee::query()
        .batch_size(5)
        .in_batches()
        .cursor((Employee::dept_id, Employee::id))
        .load(true)
        .each(async |b| {
            let rows = b.all().await?;
            batches.borrow_mut().push(rows);
            Ok(())
        })
        .on(db)
        .await
        .unwrap();
    json!(batch_ids(batches.into_inner()).await)
}

/// Q15 start, finish and a descending order.
async fn q15(db: &Db) -> Value {
    let mut ids = Vec::new();
    Employee::query()
        .batch_size(3)
        .in_batches()
        .start(eid(3))
        .finish(eid(9))
        .order(BatchOrder::Desc)
        .each_record(|e: Employee| {
            ids.push(e.id.into_inner());
            async { Ok(()) }
        })
        .on(db)
        .await
        .unwrap();
    json!({"desc": ids})
}

/// Q16 in_batches over a filtered relation.
async fn q16(db: &Db) -> Value {
    let out = RefCell::new(Vec::<Vec<i64>>::new());
    Employee::filter(Employee::active.eq(true))
        .batch_size(4)
        .in_batches()
        .each(async |b| {
            let mut ids = nums(b.relation().ids().await?);
            ids.sort_unstable();
            out.borrow_mut().push(ids);
            Ok(())
        })
        .on(db)
        .await
        .unwrap();
    json!(out.into_inner())
}

/// Q17 the shape of explain.
async fn q17(_db: &Db) -> Value {
    let ex = Employee::filter(Employee::id.eq(eid(1)))
        .explain()
        .await
        .unwrap();
    json!({
        "prefix": ex.starts_with("EXPLAIN for: "),
        "select": ex.contains("SELECT"),
        "plan_lines": ex.lines().count() - 1,
    })
}

/// Q18 a grouped subquery with having in where.
async fn q18(_db: &Db) -> Value {
    let big = Employee::query()
        .group(Employee::dept_id)
        .having(count().gt(3))
        .select(Employee::dept_id);
    let names: Vec<String> = Dept::filter(Dept::id.in_query(big))
        .order(Dept::id)
        .select(Dept::name)
        .all()
        .await
        .unwrap();
    json!(names)
}
