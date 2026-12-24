//! `relation.scoping { .. }` as a value, and what it means for a record's own read and delete.
use loco_orm::Error;

use super::*;

async fn north(db: &Db) -> Shop {
    Shop::filter(Shop::name.eq("North"))
        .first()
        .on(db)
        .await
        .unwrap()
        .unwrap()
}

#[tokio::test]
async fn a_scope_reaches_a_records_own_statements_only_when_asked_to() {
    for db in shops("own_qs_record").await {
        let record = north(&db).await;
        let other = || Shop::filter(Shop::rank.lt(0));
        // Rails' plain `scoping`: `reload` and `delete` name the key alone.
        run(&db, "UPDATE shops SET rank = 7 WHERE name = 'North'").await;
        assert_eq!(
            other()
                .scoping()
                .reload(&record)
                .on(&db)
                .await
                .unwrap()
                .rank,
            7
        );
        // `all_queries: true`: the scope is part of both.
        let all = other().scoping_all_queries();
        let missing = all.reload(&record).on(&db).await.unwrap_err();
        assert!(matches!(missing, Error::NotFound { .. }), "{missing}");
        all.delete(&record).on(&db).await.unwrap_err();
        assert_eq!(Shop::query().count().on(&db).await.unwrap(), 2);
        let mine = Shop::filter(Shop::rank.gt(0)).scoping_all_queries();
        let again = mine.reload(&record).on(&db).await.unwrap();
        assert_eq!((again.id, again.rank), (record.id, 7));

        other().scoping().delete(&record).on(&db).await.unwrap();
        assert_eq!(
            Shop::query().pluck(Shop::name).on(&db).await.unwrap(),
            ["South"]
        );
    }
}

#[tokio::test]
async fn a_nested_scope_cannot_narrow_what_the_outer_one_applies_to() {
    for db in shops("own_qs_nested").await {
        let record = north(&db).await;
        let positive = || Shop::filter(Shop::rank.gt(0));
        let south = || Shop::filter(Shop::name.eq("South"));

        let outer = positive().scoping_all_queries();
        let error = outer.scoping_with(south(), false).err().unwrap();
        assert!(
            matches!(&error, Error::Configuration(text) if text.contains("cannot be unset in a nested block")),
            "{error}"
        );
        // Told or not, the nested one applies to all queries too, with both conditions.
        for nested in [
            outer.scoping(south()),
            outer.scoping_with(south(), true).unwrap(),
        ] {
            assert_eq!(nested.all().count().on(&db).await.unwrap(), 0);
            nested.reload(&record).on(&db).await.unwrap_err();
        }
        // Inside a plain one it applies to what its own `all_queries` says.
        let plain = positive().scoping();
        let widened = plain.scoping_with(south(), true).unwrap();
        widened.reload(&record).on(&db).await.unwrap_err();
        let same = plain.scoping_with(south(), false).unwrap();
        same.reload(&record).on(&db).await.unwrap();
        assert_eq!(same.all().count().on(&db).await.unwrap(), 0);
        assert_eq!(same.unscoped().count().on(&db).await.unwrap(), 2);
    }
}
