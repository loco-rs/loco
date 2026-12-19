//! Franchise steps F01..F18 (D1836): composite primary keys, composite foreign keys, query_constraints.

use std::future::Future;
use std::pin::Pin;

use loco_orm::prelude::*;
use loco_orm::sql::*;
use serde_json::{json, Value};

use crate::schema::{Employee, Franchise, Sale, SaleItem, Shift, Store};

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

pub const ALL: &[(&str, Step)] = &[
    ("F01", |db| Box::pin(f01(db))),
    ("F02", |db| Box::pin(f02(db))),
    ("F03", |db| Box::pin(f03(db))),
    ("F04", |db| Box::pin(f04(db))),
    ("F05", |db| Box::pin(f05(db))),
    ("F06", |db| Box::pin(f06(db))),
    ("F07", |db| Box::pin(f07(db))),
    ("F08", |db| Box::pin(f08(db))),
    ("F09", |db| Box::pin(f09(db))),
    ("F10", |db| Box::pin(f10(db))),
    ("F11", |db| Box::pin(f11(db))),
    ("F12", |db| Box::pin(f12(db))),
    ("F13", |db| Box::pin(f13(db))),
    ("F14", |db| Box::pin(f14(db))),
    ("F15", |db| Box::pin(f15(db))),
    ("F16", |db| Box::pin(f16(db))),
    ("F17", |db| Box::pin(f17(db))),
    ("F18", |db| Box::pin(f18(db))),
];

fn by_key() -> Query<Store> {
    Store::query()
        .order(Store::franchise_id)
        .order(Store::number)
}

fn sorted<T: Ord>(mut v: Vec<T>) -> Vec<T> {
    v.sort();
    v
}

/// franchise.01 find, find_many, exists, ids and find_by over a composite key.
async fn f01(db: &Db) -> Value {
    let find = Store::find((1, 2), db).await.unwrap().name;
    let many: Vec<String> = Store::find_many([(2, 1), (1, 1)], db)
        .await
        .unwrap()
        .into_iter()
        .map(|s| s.name)
        .collect();
    let exists = json!([
        Store::query().contains((1, 2), db).await.unwrap(),
        Store::query().contains((9, 9), db).await.unwrap()
    ]);
    let missing = match Store::find((9, 9), db).await {
        Ok(_) => "found",
        Err(loco_orm::Error::NotFound { .. }) => "not_found",
        Err(e) => panic!("{e}"),
    };
    let ids: Vec<Value> = by_key()
        .ids(db)
        .await
        .unwrap()
        .into_iter()
        .map(|k| json!([k.0 .0, k.0 .1]))
        .collect();
    let id_of = Store::find((2, 2), db).await.unwrap();
    let same_number: Vec<String> = Store::filter(Store::number.eq(1))
        .order(Store::franchise_id)
        .select(Store::name)
        .all(db)
        .await
        .unwrap();
    let by_find_by = Store::filter(Store::franchise_id.eq(2) & Store::number.eq(2))
        .first(db)
        .await
        .unwrap()
        .map(|s| s.city);
    let sale = Sale::find((1, 4), db).await.unwrap().amount;
    json!({"find": find, "many": many, "exists": exists, "missing": missing, "ids": ids,
           "id_of": [id_of.franchise_id, id_of.number], "same_number": same_number,
           "by_find_by": by_find_by, "sale": sale})
}

/// franchise.02 has_many over a composite foreign key.
async fn f02(db: &Db) -> Value {
    let s = Store::find((1, 1), db).await.unwrap();
    let emps: Vec<String> = s
        .related(Store::employees)
        .order(Employee::id)
        .select(Employee::name)
        .all(db)
        .await
        .unwrap();
    let sales: Vec<i32> = s
        .related(Store::sales)
        .order(Sale::id)
        .select(Sale::amount)
        .all(db)
        .await
        .unwrap();
    let other: Vec<String> = Store::find((2, 1), db)
        .await
        .unwrap()
        .related(Store::employees)
        .order(Employee::id)
        .select(Employee::name)
        .all(db)
        .await
        .unwrap();
    let none = Store::find((1, 3), db)
        .await
        .unwrap()
        .related(Store::employees)
        .all(db)
        .await
        .unwrap()
        .len();
    let count = s.related(Store::employees).count(db).await.unwrap();
    let sum: i64 = s
        .related(Store::sales)
        .sum(Sale::amount, db)
        .await
        .unwrap()
        .unwrap_or(0);
    let items: Vec<String> = Sale::find((2, 5), db)
        .await
        .unwrap()
        .related(Sale::items)
        .order(SaleItem::id)
        .select(SaleItem::sku)
        .all(db)
        .await
        .unwrap();
    json!({"emps": emps, "sales": sales, "other": other, "none": none, "count": count, "sum": sum, "items": items})
}

/// franchise.03 belongs_to over a composite foreign key.
async fn f03(db: &Db) -> Value {
    let emp = Employee::find(4, db).await.unwrap();
    let emp_store = emp
        .related(Employee::store)
        .first(db)
        .await
        .unwrap()
        .unwrap()
        .name;
    let sale = Sale::find((2, 3), db).await.unwrap();
    let sale_city = sale
        .related(Sale::store)
        .first(db)
        .await
        .unwrap()
        .unwrap()
        .city;
    let preload: Vec<String> = Employee::query()
        .order(Employee::id)
        .includes(Employee::store)
        .all(db)
        .await
        .unwrap()
        .iter()
        .map(|e| e.store().name.clone())
        .collect();
    let item_sale = SaleItem::find(5, db)
        .await
        .unwrap()
        .related(SaleItem::sale)
        .first(db)
        .await
        .unwrap()
        .unwrap()
        .amount;
    let item_store: Vec<String> = SaleItem::query()
        .order(SaleItem::id)
        .includes(SaleItem::sale.includes(Sale::store))
        .all(db)
        .await
        .unwrap()
        .iter()
        .map(|i| i.sale().store().name.clone())
        .collect();
    let other = Employee::find(6, db)
        .await
        .unwrap()
        .related(Employee::store)
        .first(db)
        .await
        .unwrap()
        .unwrap()
        .city;
    json!({"emp": emp_store, "sale": sale_city, "preload": preload, "item_sale": item_sale,
           "item_store": item_store, "same_number_other_franchise": other})
}

/// franchise.04 preload of has_many and belongs_to over composite links.
async fn f04(db: &Db) -> Value {
    let stores: Vec<Value> = by_key()
        .includes(Store::employees)
        .all(db)
        .await
        .unwrap()
        .iter()
        .map(|s| {
            let names = sorted(s.employees().iter().map(|e| e.name.clone()).collect());
            json!([s.name, names])
        })
        .collect();
    let sales: Vec<Value> = by_key()
        .includes(Store::sales)
        .all(db)
        .await
        .unwrap()
        .iter()
        .map(|s| json!([s.name, sorted(s.sales().iter().map(|x| x.amount).collect())]))
        .collect();
    let owner: Vec<String> = Sale::query()
        .order(Sale::franchise_id)
        .order(Sale::id)
        .includes(Sale::store)
        .all(db)
        .await
        .unwrap()
        .iter()
        .map(|s| s.store().name.clone())
        .collect();
    json!({"stores": stores, "sales": sales, "owner": owner})
}

/// franchise.05 eager_load with a filter on the child, preload of a subset, nested.
async fn f05(db: &Db) -> Value {
    let cut: Vec<Value> = by_key()
        .distinct()
        .joins(Store::sales)
        .filter(Sale::amount.ge(1000))
        .includes(Store::sales.filter(Sale::amount.ge(1000)))
        .all(db)
        .await
        .unwrap()
        .iter()
        .map(|s| json!([s.name, sorted(s.sales().iter().map(|x| x.amount).collect())]))
        .collect();
    let whole: Vec<Value> =
        Store::filter(Store::franchise_id.eq(1) & Store::number.in_list([1, 2]))
            .order(Store::number)
            .includes(Store::sales)
            .all(db)
            .await
            .unwrap()
            .iter()
            .map(|s| json!([s.name, sorted(s.sales().iter().map(|x| x.amount).collect())]))
            .collect();
    let nested: Vec<Value> = by_key()
        .distinct()
        .joins(Store::sales)
        .joins(Sale::items)
        .filter(SaleItem::sku.eq("taco"))
        .includes(
            Store::sales
                .filter(Sale::items.any(SaleItem::sku.eq("taco")))
                .includes(Sale::items.filter(SaleItem::sku.eq("taco"))),
        )
        .all(db)
        .await
        .unwrap()
        .iter()
        .map(|s| {
            let q: Vec<i32> = sorted(
                s.sales()
                    .iter()
                    .map(|x| x.items().iter().map(|i| i.qty).sum())
                    .collect(),
            );
            json!([s.name, q])
        })
        .collect();
    json!({"cut": cut, "whole": whole, "nested": nested})
}

/// franchise.06 joins over composite links, calculations over them.
async fn f06(db: &Db) -> Value {
    let managers: Vec<String> = by_key()
        .joins(Store::employees)
        .filter(Employee::role.eq("manager"))
        .select(Store::name)
        .all(db)
        .await
        .unwrap();
    let nyc: Vec<String> = Employee::query()
        .joins(Employee::store)
        .filter(Store::city.eq("NYC"))
        .order(Employee::id)
        .select(Employee::name)
        .all(db)
        .await
        .unwrap();
    let totals: Vec<(i32, String, Option<i64>)> = Store::query()
        .joins(Store::sales)
        .order(Store::franchise_id)
        .order(Store::name)
        .group((Store::franchise_id, Store::name))
        .select((Store::franchise_id, Store::name, sum(Sale::amount)))
        .all(db)
        .await
        .unwrap();
    // Rails plucks the ordering columns with the name (`pluck(:franchise_id, :number, :name)`): PostgreSQL rejects
    // `SELECT DISTINCT` with an `ORDER BY` outside the select list.
    let deep: Vec<String> = by_key()
        .joins(Store::sales)
        .joins(Sale::items)
        .filter(SaleItem::sku.eq("soda"))
        .distinct()
        .select((Store::franchise_id, Store::number, Store::name))
        .all(db)
        .await
        .unwrap()
        .into_iter()
        .map(|(_, _, name)| name)
        .collect();
    let items_store: Vec<(String, i64)> = SaleItem::query()
        .joins(SaleItem::sale)
        .joins(Sale::store)
        .filter(Store::city.eq("Denver"))
        .order(Store::name)
        .group(Store::name)
        .select((Store::name, count_of(SaleItem::id)))
        .all(db)
        .await
        .unwrap();
    let pay: Vec<(String, Option<f64>)> = Employee::query()
        .joins(Employee::store)
        .filter(Store::franchise_id.eq(1))
        .order(Store::name)
        .group(Store::name)
        .select((Store::name, avg(Employee::salary)))
        .all(db)
        .await
        .unwrap();
    let pay: Vec<Value> = pay
        .into_iter()
        .map(|(n, a)| json!([n, a.map(|x| x as i64)]))
        .collect();
    json!({"managers": managers, "nyc": nyc,
           "totals": totals.iter().map(|(f, n, v)| json!([f, n, v])).collect::<Vec<_>>(),
           "deep": deep, "items_store": items_store, "pay": pay})
}

/// franchise.07 missing / associated over composite links.
async fn f07(db: &Db) -> Value {
    let no_employees: Vec<String> = Store::filter(Store::employees.missing())
        .order(Store::franchise_id)
        .order(Store::number)
        .select(Store::name)
        .all(db)
        .await
        .unwrap();
    let with_sales: Vec<String> = Store::filter(Store::sales.exists())
        .distinct()
        .order(Store::franchise_id)
        .order(Store::number)
        .select((Store::franchise_id, Store::number, Store::name))
        .all(db)
        .await
        .unwrap()
        .into_iter()
        .map(|(_, _, name)| name)
        .collect();
    let no_sales: Vec<String> = Store::filter(Store::sales.missing())
        .select(Store::name)
        .all(db)
        .await
        .unwrap();
    let left: Vec<i64> = Store::query()
        .left_joins(Store::employees)
        .order(Store::franchise_id)
        .order(Store::number)
        .group((Store::franchise_id, Store::number))
        .select(count_of(Employee::id))
        .all(db)
        .await
        .unwrap();
    let sale_without_items = Sale::filter(Sale::items.missing()).count(db).await.unwrap();
    json!({"no_employees": no_employees, "with_sales": with_sales, "no_sales": no_sales,
           "left": left, "sale_without_items": sale_without_items})
}

/// franchise.08 has_many through a composite link.
async fn f08(db: &Db) -> Value {
    let s = Store::find((1, 1), db).await.unwrap();
    let skus: Vec<String> = s
        .related(Store::sale_items)
        .order(SaleItem::id)
        .select(SaleItem::sku)
        .all(db)
        .await
        .unwrap();
    let qty: i64 = s
        .related(Store::sale_items)
        .sum(SaleItem::qty, db)
        .await
        .unwrap()
        .unwrap_or(0);
    let count = s.related(Store::sale_items).count(db).await.unwrap();
    let joined: Vec<String> = by_key()
        .joins(Store::sale_items)
        .distinct()
        .select((Store::franchise_id, Store::number, Store::name))
        .all(db)
        .await
        .unwrap()
        .into_iter()
        .map(|(_, _, name)| name)
        .collect();
    let preload: Vec<Value> = by_key()
        .includes(Store::sale_items)
        .all(db)
        .await
        .unwrap()
        .iter()
        .map(|x| json!([x.name, x.sale_items().len()]))
        .collect();
    let taco: Vec<(String, Option<i64>)> = Store::query()
        .joins(Store::sale_items)
        .filter(SaleItem::sku.eq("taco"))
        .order(Store::name)
        .group(Store::name)
        .select((Store::name, sum(SaleItem::qty)))
        .all(db)
        .await
        .unwrap();
    let other: Vec<String> = Store::find((2, 2), db)
        .await
        .unwrap()
        .related(Store::sale_items)
        .order(SaleItem::id)
        .select(SaleItem::sku)
        .all(db)
        .await
        .unwrap();
    json!({"skus": skus, "qty": qty, "count": count, "joined": joined, "preload": preload, "taco": taco, "other": other})
}

/// franchise.09 a nested preload down three composite links.
async fn f09(db: &Db) -> Value {
    let fs = Franchise::query()
        .order(Franchise::id)
        .includes(
            Franchise::stores
                .includes(Store::employees)
                .includes(Store::sales.includes(Sale::items)),
        )
        .all(db)
        .await
        .unwrap();
    let tree: Vec<Value> = fs
        .iter()
        .map(|f| {
            let mut stores: Vec<_> = f.stores().iter().collect();
            stores.sort_by_key(|s| s.number);
            let rows: Vec<Value> = stores
                .iter()
                .map(|s| {
                    let items: usize = s.sales().iter().map(|x| x.items().len()).sum();
                    json!([s.name, s.employees().len(), items])
                })
                .collect();
            json!([f.name, rows])
        })
        .collect();
    json!({"tree": tree})
}

async fn counts(db: &Db) -> Value {
    json!({"stores": Store::query().count(db).await.unwrap(),
           "employees": Employee::query().count(db).await.unwrap(),
           "sales": Sale::query().count(db).await.unwrap(),
           "sale_items": SaleItem::query().count(db).await.unwrap(),
           "franchises": Franchise::query().count(db).await.unwrap()})
}

/// franchise.10 create over a composite key, through an association, a duplicate key, the counter cache.
async fn f10(db: &Db) -> Value {
    let s = Store::new()
        .set(Store::franchise_id, 2)
        .set(Store::number, 3)
        .set(Store::name, "Pier")
        .set(Store::city, "Miami")
        .create(db)
        .await
        .unwrap();
    let e = s
        .assoc(Store::employees)
        .create(
            Employee::new()
                .set(Employee::name, "Jo")
                .set(Employee::role, "clerk")
                .set(Employee::salary, 40),
            db,
        )
        .await
        .unwrap();
    let e2 = Employee::new()
        .set(Employee::franchise_id, 2)
        .set(Employee::store_number, 3)
        .set(Employee::name, "Kit")
        .set(Employee::role, "cook")
        .set(Employee::salary, 45)
        .create(db)
        .await
        .unwrap();
    let _ = e;
    let dup = match Store::new()
        .set(Store::franchise_id, 1)
        .set(Store::number, 1)
        .set(Store::name, "Dup")
        .set(Store::city, "X")
        .create(db)
        .await
    {
        Ok(_) => "created",
        Err(e) if e.is_unique_violation() => "unique",
        Err(e) => panic!("{e}"),
    };
    let t = Store::find((2, 3), db).await.unwrap();
    let emps: Vec<Value> = t
        .related(Store::employees)
        .order(Employee::id)
        .select((Employee::id, Employee::name))
        .all(db)
        .await
        .unwrap()
        .into_iter()
        .map(|(i, n): (Id<Employee>, String)| json!([i.into_inner(), n]))
        .collect();
    json!({"id": [t.franchise_id, t.number], "persisted": true, "count": t.employees_count, "emps": emps,
           "e2_store": [e2.franchise_id, e2.store_number], "stamps": t.created_at == t.updated_at, "dup": dup,
           "stores": Store::query().count(db).await.unwrap()})
}

/// franchise.11 update over a composite key: record, bulk, a changed key component.
async fn f11(db: &Db) -> Value {
    Store::find((1, 2), db)
        .await
        .unwrap()
        .change()
        .set(Store::city, "Cambridge")
        .update(db)
        .await
        .unwrap();
    let n = Store::filter(Store::franchise_id.eq(2))
        .change()
        .set(Store::city, "Aurora")
        .no_touch()
        .update_all(db)
        .await
        .unwrap();
    Store::find((2, 2), db)
        .await
        .unwrap()
        .change()
        .set(Store::name, "Bazaar")
        .no_touch()
        .update(db)
        .await
        .unwrap();
    let k = Store::find((1, 3), db).await.unwrap();
    let moved_to = k.change().set(Store::number, 7).update(db).await.unwrap();
    let denver: Vec<Value> = Store::filter(Store::franchise_id.eq(2))
        .order(Store::number)
        .select((Store::number, Store::city, Store::name))
        .all(db)
        .await
        .unwrap()
        .into_iter()
        .map(|(n, c, name): (i32, String, String)| json!([n, c, name]))
        .collect();
    json!({"city": Store::find((1, 2), db).await.unwrap().city, "n": n, "denver": denver,
           "moved": Store::query().contains((1, 7), db).await.unwrap(),
           "old": Store::query().contains((1, 3), db).await.unwrap(),
           "k_id": [moved_to.franchise_id, moved_to.number]})
}

/// franchise.17 destroy a store: its employees, sales and the sale items under them go; the counter follows an employee.
async fn f17(db: &Db) -> Value {
    let before = counts(db).await;
    Store::find((1, 1), db)
        .await
        .unwrap()
        .destroy(db)
        .await
        .unwrap();
    let mid = counts(db).await;
    Employee::find(4, db)
        .await
        .unwrap()
        .destroy(db)
        .await
        .unwrap();
    let after = counts(db).await;
    let harbor = Store::find((1, 2), db).await.unwrap().employees_count;
    let left: Vec<String> = Employee::query()
        .order(Employee::id)
        .select(Employee::name)
        .all(db)
        .await
        .unwrap();
    let orphans = SaleItem::filter(SaleItem::sale.missing())
        .count(db)
        .await
        .unwrap();
    json!({"before": before, "after_store": mid, "harbor_count": harbor, "after_employee": after,
           "left": left, "orphans": orphans})
}

/// franchise.18 destroy a franchise: stores, then their employees, sales and items.
async fn f18(db: &Db) -> Value {
    let before = counts(db).await;
    Franchise::find(2, db)
        .await
        .unwrap()
        .destroy(db)
        .await
        .unwrap();
    let after = counts(db).await;
    let stores: Vec<String> = by_key().select(Store::name).all(db).await.unwrap();
    json!({"before": before, "after": after, "stores": stores,
           "shifts": Shift::query().count(db).await.unwrap()})
}

/// franchise.12 first / last / find_each order by every key column.
async fn f12(db: &Db) -> Value {
    let seen = std::sync::Mutex::new(Vec::new());
    Store::query()
        .batch_size(2)
        .find_each(db, async |s: Store| {
            seen.lock().unwrap().push(s.name.clone());
            Ok(())
        })
        .await
        .unwrap();
    let sales = std::sync::Mutex::new(Vec::new());
    Sale::query()
        .batch_size(3)
        .find_each(db, async |s: Sale| {
            sales.lock().unwrap().push(json!([s.franchise_id, s.id]));
            Ok(())
        })
        .await
        .unwrap();
    let first = Store::query().first(db).await.unwrap().unwrap().name;
    let last = Store::query().last(db).await.unwrap().unwrap().name;
    let first2: Vec<String> = Store::query()
        .limit(2)
        .all(db)
        .await
        .unwrap()
        .into_iter()
        .map(|s| s.name)
        .collect();
    let sale_first = Sale::query().first(db).await.unwrap().unwrap();
    let sale_last = Sale::query().last(db).await.unwrap().unwrap();
    let ordered_first = Store::query()
        .order(Store::number)
        .first(db)
        .await
        .unwrap()
        .unwrap()
        .name;
    json!({"first": first, "last": last, "first2": first2,
           "last2": Store::query().last_n(2, db).await.unwrap().into_iter().map(|s| s.name).collect::<Vec<_>>(),
           "sale_first": [sale_first.franchise_id, sale_first.id], "sale_last": [sale_last.franchise_id, sale_last.id],
           "each": seen.into_inner().unwrap(), "sales": sales.into_inner().unwrap(), "ordered_first": ordered_first})
}

/// franchise.13 where over key tuples.
async fn f13(db: &Db) -> Value {
    let names = |q: Query<Store>| {
        q.order(Store::franchise_id)
            .order(Store::number)
            .select(Store::name)
    };
    let in_keys = names(Store::query().filter_keys([(1, 1), (2, 2)]))
        .all(db)
        .await
        .unwrap();
    let gone = Store::find_many([(1, 1), (2, 2)], db).await.unwrap();
    let not_in: Vec<String> = names(Store::query().excluding(&gone))
        .all(db)
        .await
        .unwrap();
    let one: Vec<String> = Store::query()
        .filter_keys([(1, 7)])
        .select(Store::city)
        .all(db)
        .await
        .unwrap();
    let ids_f1: Vec<Value> = Store::filter(Store::franchise_id.eq(1))
        .order(Store::number)
        .ids(db)
        .await
        .unwrap()
        .into_iter()
        .map(|k| json!([k.0 .0, k.0 .1]))
        .collect();
    let pluck: Vec<Value> = by_key()
        .select((Store::franchise_id, Store::number))
        .all(db)
        .await
        .unwrap()
        .into_iter()
        .map(|(f, n): (i32, i32)| json!([f, n]))
        .collect();
    let sale_ids: Vec<Value> = Sale::filter(Sale::franchise_id.eq(2))
        .order(Sale::id)
        .ids(db)
        .await
        .unwrap()
        .into_iter()
        .map(|k| json!([k.0 .0, k.0 .1]))
        .collect();
    let mixed: Vec<String> = Store::filter(Store::city.eq("Denver"))
        .filter_keys([(2, 1), (1, 1)])
        .select(Store::name)
        .all(db)
        .await
        .unwrap();
    json!({"in": in_keys, "not_in": not_in, "one": one, "ids_f1": ids_f1, "pluck": pluck,
           "sale_ids": sale_ids, "mixed": mixed})
}

/// franchise.14 calculations on composite-keyed tables.
async fn f14(db: &Db) -> Value {
    let by_franchise: Vec<Value> = Sale::query()
        .order(Sale::franchise_id)
        .group(Sale::franchise_id)
        .select((Sale::franchise_id, sum(Sale::amount)))
        .all(db)
        .await
        .unwrap()
        .into_iter()
        .map(|(f, v): (i32, Option<i64>)| json!([f, v]))
        .collect();
    let items_by_store: Vec<Value> = Sale::query()
        .joins(Sale::items)
        .order(Sale::franchise_id)
        .order(Sale::store_number)
        .group((Sale::franchise_id, Sale::store_number))
        .select((Sale::franchise_id, Sale::store_number, sum(SaleItem::qty)))
        .all(db)
        .await
        .unwrap()
        .into_iter()
        .map(|(f, n, v): (i32, i32, Option<i64>)| json!([f, n, v]))
        .collect();
    let stores = Sale::query()
        .select(Sale::store_number)
        .distinct()
        .size(db)
        .await
        .unwrap();
    let min_day: Option<String> = Sale::filter(Sale::amount.ge(1000))
        .minimum(Sale::day, db)
        .await
        .unwrap();
    let max: Option<i32> = Sale::query().maximum(Sale::amount, db).await.unwrap();
    let cached = Store::query()
        .sum(Store::employees_count, db)
        .await
        .unwrap()
        .unwrap_or(0);
    let avg: Option<f64> = Sale::filter(Sale::franchise_id.eq(1))
        .average(Sale::amount, db)
        .await
        .unwrap();
    let per_store_items: Vec<Value> = SaleItem::query()
        .joins(SaleItem::sale)
        .order(Sale::franchise_id)
        .order(Sale::store_number)
        .group((Sale::franchise_id, Sale::store_number))
        .select((
            Sale::franchise_id,
            Sale::store_number,
            count_of(SaleItem::id),
        ))
        .all(db)
        .await
        .unwrap()
        .into_iter()
        .map(|(f, n, v): (i32, i32, i64)| json!([f, n, v]))
        .collect();
    json!({"by_franchise": by_franchise, "items_by_store": items_by_store, "count": Sale::query().count(db).await.unwrap(),
           "stores": stores, "min_day": min_day, "max": max, "cached": cached, "avg": avg.map(|a| a as i64),
           "per_store_items": per_store_items})
}

/// franchise.15 moving rows between stores: both columns follow, counters and touch move with them.
async fn f15(db: &Db) -> Value {
    let e = Employee::find(1, db).await.unwrap();
    let harbor = Store::find((1, 2), db).await.unwrap();
    e.assoc(Employee::store).set(&harbor, db).await.unwrap();
    let sale = Sale::find((1, 5), db).await.unwrap();
    sale.assoc(Sale::store).set(&harbor, db).await.unwrap();
    let s2 = Store::find((1, 2), db).await.unwrap();
    let one = Sale::find((1, 1), db).await.unwrap();
    s2.assoc(Store::sales).push(&one, db).await.unwrap();
    let five = Employee::find(5, db).await.unwrap();
    s2.assoc(Store::employees).delete(&five, db).await.unwrap();
    let mid = json!({"a": Store::find((1, 1), db).await.unwrap().employees_count,
                     "b": Store::find((1, 2), db).await.unwrap().employees_count});
    let e = Employee::find(1, db).await.unwrap();
    let sale = Sale::find((1, 5), db).await.unwrap();
    let sale_ids = |s: Store| async move {
        s.related(Store::sales)
            .order(Sale::id)
            .select(Sale::id)
            .all(db)
            .await
            .unwrap()
    };
    let emp_names = |s: Store| async move {
        s.related(Store::employees)
            .order(Employee::id)
            .select(Employee::name)
            .all(db)
            .await
            .unwrap()
    };
    let s1 = Store::find((1, 1), db).await.unwrap();
    let counts_v: Vec<i32> = by_key()
        .select(Store::employees_count)
        .all(db)
        .await
        .unwrap();
    json!({"mid": mid, "cols": [e.franchise_id, e.store_number], "sale": [sale.franchise_id, sale.store_number],
           "s2_sales": sale_ids(s2.clone()).await, "s2_emps": emp_names(s2).await,
           "s1_sales": sale_ids(s1.clone()).await, "s1_emps": emp_names(s1).await, "counts": counts_v})
}

/// franchise.16 insert_many and upsert_many over a composite key, and query_constraints on update and destroy.
async fn f16(db: &Db) -> Value {
    let a = Store::insert_all([
        Store::new()
            .set(Store::franchise_id, 3)
            .set(Store::number, 1)
            .set(Store::name, "X")
            .set(Store::city, "Y"),
        Store::new()
            .set(Store::franchise_id, 3)
            .set(Store::number, 2)
            .set(Store::name, "X2")
            .set(Store::city, "Y2"),
    ])
    .run(db)
    .await
    .unwrap();
    let b = Store::upsert_all([
        Store::new()
            .set(Store::franchise_id, 3)
            .set(Store::number, 1)
            .set(Store::name, "Xnew")
            .set(Store::city, "Z"),
        Store::new()
            .set(Store::franchise_id, 3)
            .set(Store::number, 3)
            .set(Store::name, "X3")
            .set(Store::city, "Q"),
    ])
    .on_conflict((Store::franchise_id, Store::number))
    .update((Store::name, Store::city))
    .run(db)
    .await
    .unwrap();
    let c = Shift::insert_all([Shift::new()
        .set(Shift::id, Id::new(50))
        .set(Shift::franchise_id, 1)
        .set(Shift::label, "split")
        .set(Shift::hours, 3)])
    .run(db)
    .await
    .unwrap();
    let sh = Shift::find(50, db).await.unwrap();
    sh.change().set(Shift::hours, 9).update(db).await.unwrap();
    let moved = Shift::filter(Shift::franchise_id.eq(1))
        .sum(Shift::hours, db)
        .await
        .unwrap()
        .unwrap_or(0);
    Shift::find(50, db)
        .await
        .unwrap()
        .destroy(db)
        .await
        .unwrap();
    let stores: Vec<Value> = Store::filter(Store::franchise_id.eq(3))
        .order(Store::number)
        .select((
            Store::number,
            Store::name,
            Store::city,
            Store::employees_count,
        ))
        .all(db)
        .await
        .unwrap()
        .into_iter()
        .map(|(n, name, city, ec): (i32, String, String, i32)| json!([n, name, city, ec]))
        .collect();
    json!({"inserted": a, "upserted": b, "shifts": c, "stores": stores, "hours": moved,
           "left": Shift::filter(Shift::franchise_id.eq(1)).count(db).await.unwrap(),
           "query_constraints": Shift::query_constraints_list()})
}
