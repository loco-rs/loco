//! The text of a statement where another text would mean something else.
use loco_orm::sql::{case, exists, val};

use super::*;

fn sql<S: Send + Sync>(query: &Query<Item, S>) -> String {
    query.to_sql(Dialect::Sqlite).unwrap()
}

/// `?` inside a quoted text or name is a character, not a value to bind.
#[tokio::test]
async fn a_question_mark_in_quotes_takes_no_value() {
    for db in shops("own_qt_marks").await {
        for text in [
            "name <> 'why?' AND name = ?",
            "name <> 'say \"why?' AND name = ?",
            "\"items\".\"name\" <> 'a' AND name = ?",
            "name <> 'it''s?' AND name = ?",
        ] {
            let found = Item::filter(raw::condition(text).bind("Tea".to_owned())).pluck(Item::name);
            assert_eq!(found.on(&db).await.unwrap(), ["Tea"], "{text}");
        }
        run(&db, "ALTER TABLE items ADD COLUMN \"it's?\" text").await;
        let odd =
            Item::filter(raw::condition("\"it's?\" IS NULL AND name = ?").bind("Mug".to_owned()));
        assert_eq!(odd.pluck(Item::name).on(&db).await.unwrap(), ["Mug"]);
    }
}

#[test]
fn values_written_into_a_condition() {
    let day = |text: &str| text.parse::<NaiveDateTime>().unwrap();
    let write = |cond: raw::RawCond| cond.sanitized(Dialect::Postgres).unwrap();
    assert_eq!(write(raw::condition("a = ?").bind(true)), "a = TRUE");
    assert_eq!(write(raw::condition("a = ?").bind(false)), "a = FALSE");
    let price: Decimal = "1.50".parse().unwrap();
    assert_eq!(write(raw::condition("a = ?").bind(price)), "a = 1.5");
    let noon = "2024-05-06T12:00:00";
    assert_eq!(
        write(raw::condition("a = ?").bind(day(noon))),
        "a = '2024-05-06 12:00:00'"
    );
    let later = write(raw::condition("a = ?").bind(day("2024-05-06T12:00:00.25")));
    assert!(later.starts_with("a = '2024-05-06 12:00:00.25"), "{later}");
}

/// A comment given with its own marks keeps its words.
#[test]
fn a_comment_loses_only_its_marks() {
    for (note, want) in [
        ("/*slow*/", "/* slow */"),
        ("/* slow */", "/* slow */"),
        ("/*+ slow */", "/* slow */"),
        ("slow", "/* slow */"),
        ("a */ b", "/* a * / b */"),
    ] {
        let text = sql(&Item::query().annotate(note));
        assert!(text.contains(want), "{note}: {text}");
    }
    let hinted = Item::query().optimizer_hints("One").optimizer_hints("Two");
    let text = hinted.to_sql(Dialect::Postgres).unwrap();
    assert!(text.starts_with("SELECT /*+ One Two */ "), "{text}");
}

/// Each clause given after a union is about the whole of it.
#[tokio::test]
async fn a_clause_after_a_union_covers_the_union() {
    for db in shops("own_qt_union").await {
        let both = || {
            let one = Item::filter(Item::name.eq("Tea"));
            one.union_all(Item::filter(Item::shop_id.eq(Id::<Shop>::new(1))))
        };
        assert_eq!(both().all().on(&db).await.unwrap().len(), 3);
        assert_eq!(both().limit(1).all().on(&db).await.unwrap().len(), 1);
        let rest = both().order(Item::id.asc()).offset(1).limit(9);
        assert_eq!(rest.all().on(&db).await.unwrap().len(), 2);
        assert_eq!(both().distinct().all().on(&db).await.unwrap().len(), 2);
        assert_eq!(
            both()
                .filter(Item::name.eq("Tea"))
                .all()
                .on(&db)
                .await
                .unwrap()
                .len(),
            2
        );
        let names = both().order(Item::name.desc()).all().on(&db).await.unwrap();
        let names: Vec<_> = names.iter().map(|item| item.name.as_str()).collect();
        assert_eq!(names, ["Tea", "Tea", "Coffee"]);
        let counts = both().group(Item::name).count().on(&db).await.unwrap();
        assert_eq!((counts.len(), counts["Coffee"], counts["Tea"]), (2, 1, 2));
    }
}

/// Conditions inside other conditions, on rows that tell the readings apart.
#[tokio::test]
async fn a_condition_inside_another_keeps_its_own_reading() {
    for db in shops("own_qt_nested").await {
        let open = || {
            exists(
                Item::filter(Item::name.eq("Tea"))
                    .correlate::<Shop>()
                    .filter(Item::shop_id.eq(Shop::id)),
            )
        };
        let one = || case().when(open(), val(1_i64)).otherwise(0);
        for (query, want) in [
            (Shop::filter(!open()), &["South"][..]),
            (Shop::filter(!!open()), &["North"]),
            (Shop::filter(open() | Shop::rank.lt(0)), &["North", "South"]),
            (
                Shop::filter(!(open() & Shop::rank.lt(0))),
                &["North", "South"],
            ),
            (
                Shop::filter(!(Shop::rank.gt(0) | Shop::rank.lt(-5))),
                &["South"],
            ),
            (Shop::filter(one().eq(0)), &["South"]),
        ] {
            let names = query.order(Shop::id.asc()).pluck(Shop::name);
            assert_eq!(names.on(&db).await.unwrap(), want);
        }
    }
}

/// Every text contains the empty text, and NULL contains nothing, as `LIKE '%%'` answers.
#[tokio::test]
async fn an_empty_text_is_in_every_text_and_not_in_null() {
    for db in &shops("own_qt_empty").await {
        run(db, "ALTER TABLE items ADD COLUMN label text").await;
        run(db, "UPDATE items SET label = '' WHERE name = 'Tea'").await;
        run(db, "UPDATE items SET label = 'x' WHERE name = 'Mug'").await;
        let label = || loco_orm::sql::raw_expr::<String>("label");
        let count = async |cond| Item::filter(cond).count().on(db).await.unwrap();
        for empty in [
            label().contains(""),
            label().starts_with(""),
            label().ends_with(""),
        ] {
            assert_eq!(count(empty).await, 2);
        }
        assert_eq!(count(!label().contains("")).await, 0);
        assert_eq!(count(label().ends_with("x")).await, 1);
        // The row with the empty text.
        for x in [
            label().contains("x"),
            label().starts_with("x"),
            label().ends_with("x"),
        ] {
            assert_eq!(count(!x).await, 1);
        }
    }
}
