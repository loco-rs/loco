//! What is counted: records and not the rows of a join, values and not NULLs.
use std::collections::HashMap;

use loco_orm::raw;

use super::support::statements;
use super::*;

#[model(table_name = "stores")]
#[has_many(wares: Ware)]
pub struct Store {
    pub id: Id<Store>,
    pub name: String,
    pub rank: Option<i64>,
}

#[model(table_name = "wares")]
#[belongs_to(store: Store)]
pub struct Ware {
    pub id: Id<Ware>,
    pub store_id: Id<Store>,
    pub name: String,
}

#[model(table_name = "rooms", primary_key = (floor, door))]
#[has_many(beds: Bed, foreign_key = (floor, door))]
pub struct Room {
    pub floor: i64,
    pub door: i64,
    pub kind: Option<String>,
}

#[model(table_name = "beds")]
#[belongs_to(room: Room, foreign_key = (floor, door))]
pub struct Bed {
    pub id: Id<Bed>,
    pub floor: i64,
    pub door: i64,
}

loco_orm::alias!(OtherWares = Ware as "other_wares");

/// `North` (rank 1) has 3 wares, `South` (no rank) 1, `East` (1) 2 and `West` (2) none.
async fn stores(name: &str) -> Vec<Db> {
    let mut out = Vec::new();
    for options in targets(name).await {
        let db = Db::connect_with(options).await.unwrap();
        let key = if db.dialect() == Dialect::Postgres {
            "bigserial PRIMARY KEY"
        } else {
            "INTEGER PRIMARY KEY"
        };
        for sql in [
            &format!("CREATE TABLE stores (id {key}, name text NOT NULL, rank bigint)"),
            &format!("CREATE TABLE wares (id {key}, store_id bigint NOT NULL, name text NOT NULL)"),
            "INSERT INTO stores (name, rank) VALUES ('North', 1), ('South', NULL), ('East', 1), ('West', 2)",
            "INSERT INTO wares (store_id, name) VALUES (3, 'Bun'), (1, 'Tea'), (1, 'Coffee'), (2, 'Mug'), (3, 'Jug'), (1, 'Cup')",
            "CREATE TABLE rooms (floor bigint, door bigint, kind text, PRIMARY KEY (floor, door))",
            &format!("CREATE TABLE beds (id {key}, floor bigint NOT NULL, door bigint NOT NULL)"),
            "INSERT INTO rooms VALUES (1, 1, 'x'), (1, 2, 'x'), (2, 1, NULL)",
            "INSERT INTO beds (floor, door) VALUES (1, 1), (1, 1), (1, 1), (1, 2)",
        ] {
            run(&db, sql).await;
        }
        out.push(db);
    }
    out
}

/// `count`, `size`, `many` and `exactly_one` of a query.
macro_rules! counts {
    ($query:expr, $db:expr) => {{
        let q = $query;
        (
            q.clone().count().on($db).await.unwrap(),
            q.clone().size().on($db).await.unwrap(),
            q.clone().many().on($db).await.unwrap(),
            q.exactly_one().on($db).await.unwrap(),
        )
    }};
}

/// The join of an eager load repeats a record: it is still counted once.
#[tokio::test]
async fn an_eager_load_counts_records() {
    for db in stores("own_ct_records").await {
        let db = &db;
        let eager = || Store::query().eager_load(Store::wares);
        assert_eq!(counts!(eager(), db), (4, 4, true, false));
        let north = || eager().filter(Store::name.eq("North"));
        assert_eq!(counts!(north(), db), (1, 1, false, true));
        let none = eager().filter(Store::name.eq("Nowhere"));
        assert_eq!(counts!(none, db), (0, 0, false, false));
        assert_eq!(counts!(eager().limit(0), db), (0, 0, false, false));
        assert_eq!(counts!(eager().limit(1), db), (1, 1, false, true));
        assert_eq!(counts!(eager().limit(2), db), (2, 2, true, false));
        assert_eq!(counts!(eager().distinct(), db), (4, 4, true, false));
        let last = eager().order(Store::id).limit(5).offset(3);
        assert_eq!(counts!(last, db), (1, 1, false, true));
        let by_ware = eager().order(Ware::id);
        assert_eq!(counts!(by_ware, db), (4, 4, true, false));
        let named = || Store::query().eager_load_as::<OtherWares, _, _>(Store::wares);
        assert_eq!(counts!(named(), db), (4, 4, true, false));
        assert_eq!(counts!(named().limit(2), db), (2, 2, true, false));

        assert!(!north().is_empty().on(db).await.unwrap());
        assert!(north().exists().on(db).await.unwrap());

        let page = eager().paginate(1, 3).on(db).await.unwrap();
        assert_eq!(
            (page.total_items, page.total_pages, page.items.len()),
            (4, 2, 3)
        );
        let page = north().paginate(1, 3).on(db).await.unwrap();
        assert_eq!(
            (page.total_items, page.total_pages, page.items.len()),
            (1, 1, 1)
        );

        let mut sizes = Vec::new();
        let batches = eager()
            .batch_size(2)
            .in_batches()
            .all()
            .on(db)
            .await
            .unwrap();
        for batch in batches {
            sizes.push(batch.relation().size().on(db).await.unwrap());
        }
        assert_eq!(sizes, [2, 2]);

        let mut seen = Vec::new();
        let walk = eager().batch_size(2).find_each(|store| {
            seen.push((store.name.clone(), store.wares().len()));
            async { Ok(()) }
        });
        assert_eq!(walk.on(db).await.unwrap(), 4);
        let found = seen.iter().map(|(name, wares)| (name.as_str(), *wares));
        let every = [("North", 3), ("South", 1), ("East", 2), ("West", 0)];
        assert_eq!(found.collect::<Vec<_>>(), every);

        // The rows of a batch are records, read with it or after it.
        for load in [false, true] {
            let mut ids = Vec::new();
            let batches = eager().batch_size(2).in_batches().load(load);
            for batch in batches.all().on(db).await.unwrap() {
                assert_eq!(
                    batch.relation().limit(5).all().on(db).await.unwrap().len(),
                    2
                );
                let rows = batch.all().on(db).await.unwrap();
                ids.push(rows.into_iter().map(|s| s.name).collect::<Vec<_>>());
            }
            assert_eq!(ids, [["North", "South"], ["East", "West"]]);
        }
    }
}

/// `includes` read through a join because the query names its table.
#[tokio::test]
async fn an_included_relation_a_condition_names_counts_records() {
    for db in stores("own_ct_included").await {
        let db = &db;
        let some = || {
            Store::query()
                .includes(Store::wares)
                .filter(raw::condition("wares.name LIKE '%u%'"))
                .references(Store::wares)
        };
        assert_eq!(some().all().on(db).await.unwrap().len(), 3);
        assert_eq!(counts!(some(), db), (3, 3, true, false));
        assert!(some().exists().on(db).await.unwrap());
        assert_eq!(some().paginate(1, 9).on(db).await.unwrap().total_items, 3);
    }
}

/// Counting stays one statement.
#[tokio::test]
async fn an_eager_count_is_one_statement() {
    for db in stores("own_ct_sent").await {
        let log = statements(&db);
        let eager = || Store::query().eager_load(Store::wares);
        eager().size().on(&db).await.unwrap();
        eager().limit(2).size().on(&db).await.unwrap();
        eager().many().on(&db).await.unwrap();
        eager().limit(2).count().on(&db).await.unwrap();
        let sent = log.all();
        assert_eq!(sent.len(), 4, "{sent:?}");
        assert!(
            sent.iter().all(|s| s.contains(r#"DISTINCT "stores"."id""#)),
            "{sent:?}"
        );
    }
}

/// The load reads a join that was there: the records are counted as Rails does, in either order of the two calls.
#[tokio::test]
async fn an_eager_load_of_a_joined_relation_counts_records() {
    for db in stores("own_qc_joined").await {
        let at = db.dialect();
        let first = || Store::query().joins(Store::wares).eager_load(Store::wares);
        let last = || Store::query().eager_load(Store::wares).joins(Store::wares);
        let outer = || {
            Store::query()
                .left_joins(Store::wares)
                .eager_load(Store::wares)
        };
        assert_eq!(first().count().on(&db).await.unwrap(), 3, "{at:?}");
        assert_eq!(last().count().on(&db).await.unwrap(), 3, "{at:?}");
        assert_eq!(outer().count().on(&db).await.unwrap(), 4, "{at:?}");
        assert_eq!(first().all().on(&db).await.unwrap().len(), 3, "{at:?}");
        assert_eq!(first().pluck(Store::id).on(&db).await.unwrap().len(), 6);
        // A preload reads no join: the rows of the join are counted.
        let preload = Store::query().joins(Store::wares).preload(Store::wares);
        assert_eq!(preload.count().on(&db).await.unwrap(), 6, "{at:?}");
        db.close().await;
    }
}

/// A composite key is counted as a pair.
#[tokio::test]
async fn an_eager_load_over_a_composite_key_counts_records() {
    for db in stores("own_ct_pairs").await {
        let db = &db;
        let eager = || Room::query().eager_load(Room::beds);
        assert_eq!(counts!(eager(), db), (3, 3, true, false));
        assert_eq!(counts!(eager().limit(2), db), (2, 2, true, false));
        let one = eager().filter(Room::floor.eq(1)).filter(Room::door.eq(1));
        assert_eq!(counts!(one, db), (1, 1, false, true));
        let kinds = eager().order(Room::floor).select(Room::kind);
        let kinds = kinds.all().on(db).await.unwrap();
        assert_eq!(kinds, [Some("x".into()), Some("x".into()), None]);
        // Rails sends `COUNT(DISTINCT a, b)`, which neither database reads.
        assert!(eager().group(Room::kind).count().on(db).await.is_err());
    }
}

/// `count` counts the values of a selected column, `size` the rows.
#[tokio::test]
async fn a_selected_column_counts_its_values() {
    for db in stores("own_ct_values").await {
        let db = &db;
        macro_rules! counted {
            ($query:expr) => {{
                let q = $query;
                (
                    q.clone().count().on(db).await.unwrap(),
                    q.size().on(db).await.unwrap(),
                )
            }};
        }
        let ranks = || Store::query().select(Store::rank);
        assert_eq!(counted!(ranks()), (3, 4));
        assert_eq!(counted!(ranks().distinct()), (2, 3));
        assert_eq!(counted!(ranks().distinct().limit(3)), (2, 3));
        let three = ranks().order(Store::id).limit(3);
        assert_eq!(counts!(three, db), (2, 3, true, false));
        // The two rows looked at are North (1) and South (NULL).
        assert!(!ranks().order(Store::id).many().on(db).await.unwrap());
        assert!(ranks().order(Store::id).exactly_one().on(db).await.unwrap());
        let south = ranks().filter(Store::name.eq("South"));
        assert_eq!(counts!(south, db), (0, 1, false, false));
        assert_eq!(counts!(ranks().limit(0), db), (0, 0, false, false));

        let narrowed = || Store::query().narrow_select(Store::rank);
        assert_eq!(counted!(narrowed()), (3, 4));
        assert_eq!(counted!(narrowed().distinct()), (2, 3));
        assert!(!narrowed().order(Store::id).many().on(db).await.unwrap());
        let names = Store::query().narrow_select(Store::name).order(Store::id);
        assert_eq!(counts!(names, db), (4, 4, true, false));

        // Of several the last is counted.
        let pair = || Store::query().select((Store::name, Store::rank));
        assert_eq!(counted!(pair().distinct()), (3, 4));
        assert_eq!(counted!(pair().order(Store::id).limit(3)), (2, 3));
        let turned = Store::query().select((Store::rank, Store::name));
        assert_eq!(counted!(turned.distinct()), (4, 4));

        for (text, want) in [
            ("rank", 3),
            ("1", 4),
            ("*", 4),
            ("DISTINCT rank", 2),
            ("rank + 1", 3),
        ] {
            let selected = Store::query().select(raw::condition(text).expr::<i64>());
            assert_eq!(selected.count().on(db).await.unwrap(), want, "{text}");
        }
        let named = || Store::query().select(Store::rank.as_(Store::rank));
        assert_eq!(named().count().on(db).await.unwrap(), 3);
        assert_eq!(named().limit(9).count().on(db).await.unwrap(), 3);
    }
}

/// The groups count what an ungrouped query would.
#[tokio::test]
async fn groups_count_a_selected_column_and_records() {
    for db in stores("own_ct_groups").await {
        let db = &db;
        let of = |pairs: &[(&str, i64)]| -> HashMap<String, i64> {
            pairs.iter().map(|(k, n)| ((*k).to_owned(), *n)).collect()
        };
        let ones = of(&[("North", 1), ("South", 1), ("East", 1), ("West", 1)]);
        let ranks = Store::query().narrow_select(Store::rank);
        let got = ranks
            .clone()
            .group(Store::name)
            .count()
            .on(db)
            .await
            .unwrap();
        assert_eq!(
            got,
            of(&[("North", 1), ("South", 0), ("East", 1), ("West", 1)])
        );
        let got = ranks
            .clone()
            .distinct()
            .group(Store::rank)
            .count()
            .on(db)
            .await
            .unwrap();
        assert_eq!(got, HashMap::from([(Some(1), 1), (None, 0), (Some(2), 1)]));

        let eager = Store::query().eager_load(Store::wares);
        let got = eager
            .clone()
            .group(Store::name)
            .count()
            .on(db)
            .await
            .unwrap();
        assert_eq!(got, ones);
        let got = eager.narrow_select(Store::rank).group(Store::name).count();
        assert_eq!(got.on(db).await.unwrap(), ones);

        // A plain join counts its rows until the query is distinct.
        let joined = Store::query().joins(Store::wares);
        let got = joined
            .clone()
            .group(Store::name)
            .count()
            .on(db)
            .await
            .unwrap();
        assert_eq!(got, of(&[("North", 3), ("South", 1), ("East", 2)]));
        let got = joined
            .distinct()
            .group(Store::name)
            .count()
            .on(db)
            .await
            .unwrap();
        assert_eq!(got, of(&[("North", 1), ("South", 1), ("East", 1)]));
    }
}

/// A selection under an eager load reads one row for each record, at its first place in the order.
#[tokio::test]
async fn a_selection_under_an_eager_load_reads_records() {
    for db in stores("own_ct_selected").await {
        let db = &db;
        let by_ware = || {
            Store::query()
                .eager_load(Store::wares)
                .filter(Store::name.ne("West"))
                .order(Ware::id)
        };
        let names = || by_ware().select(Store::name);
        assert_eq!(
            names().all().on(db).await.unwrap(),
            ["East", "North", "South"]
        );
        assert_eq!(counts!(names(), db), (3, 3, true, false));
        assert_eq!(names().first().on(db).await.unwrap().unwrap(), "East");
        assert_eq!(
            names().limit(2).all().on(db).await.unwrap(),
            ["East", "North"]
        );
        let window = names().limit(3).offset(1);
        let read = window.clone().all().on(db).await.unwrap();
        assert_eq!(window.size().on(db).await.unwrap(), read.len());
        let window = Store::query()
            .eager_load(Store::wares)
            .order(Store::name)
            .select(Store::name)
            .limit(2)
            .offset(1);
        assert_eq!(
            window.clone().all().on(db).await.unwrap(),
            ["North", "South"]
        );
        assert_eq!(counts!(window, db), (2, 2, true, false));
        assert!(names()
            .offset(9)
            .limit(1)
            .all()
            .on(db)
            .await
            .unwrap()
            .is_empty());
        let north = names().filter(Store::name.eq("North"));
        assert_eq!(north.one().on(db).await.unwrap(), "North");

        // Equal values of different records stay apart, `distinct` or not.
        let ranks = || by_ware().select(Store::rank);
        assert_eq!(
            ranks().all().on(db).await.unwrap(),
            [Some(1), Some(1), None]
        );
        assert_eq!(
            ranks().distinct().all().on(db).await.unwrap(),
            [Some(1), Some(1), None]
        );
        assert_eq!(ranks().count().on(db).await.unwrap(), 3);
        assert_eq!(ranks().distinct().count().on(db).await.unwrap(), 1);

        // The same with the eager load after the selection.
        let after = Store::query()
            .select(Store::name)
            .eager_load(Store::wares)
            .order(Ware::id)
            .filter(Store::name.ne("West"));
        assert_eq!(
            after.clone().all().on(db).await.unwrap(),
            ["East", "North", "South"]
        );
        assert_eq!(counts!(after, db), (3, 3, true, false));

        // `pluck` reads the rows of the join, of the records a window picks.
        let all = by_ware().pluck(Store::name).on(db).await.unwrap();
        assert_eq!(all, ["East", "North", "North", "South", "East", "North"]);
        let two = by_ware().limit(2).pluck(Store::name).on(db).await.unwrap();
        assert_eq!(two, ["East", "North", "North", "East", "North"]);
        assert_eq!(
            by_ware().pick(Store::name).on(db).await.unwrap().unwrap(),
            "East"
        );

        // An aggregate is of the rows of the join.
        let rows = Store::query()
            .eager_load(Store::wares)
            .select(loco_orm::expr::count());
        assert_eq!(rows.all().on(db).await.unwrap(), [7]);
    }
}
