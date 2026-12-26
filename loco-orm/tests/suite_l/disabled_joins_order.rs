//! A `disable_joins` relation whose middle link is ordered: the rows come in the order of that
//! link's ids, those of one id in the query's own order (Rails 8.1
//! `DisableJoinsAssociationRelation`), and no statement reads the rows of another owner.

use super::common::{pg, sqlite};
use loco_orm::prelude::*;
use loco_orm::query_assertions::capture_queries;
use loco_orm::{raw, Dialect};

#[model(table_name = "djo_xes")]
#[has_many(oys: Y, scope = |q| q.order(Y::id.desc()))]
#[has_many(ozs: Z, through = oys, source = zs, disable_joins)]
pub struct X {
    pub id: Id<X>,
}

#[model(table_name = "djo_ys")]
#[belongs_to(x: X)]
#[has_many(zs: Z)]
pub struct Y {
    pub id: Id<Y>,
}

#[model(table_name = "djo_zs")]
#[belongs_to(y: Y)]
pub struct Z {
    pub id: Id<Z>,
    pub n: i32,
}

fn ids(rows: &[Z]) -> Vec<i64> {
    rows.iter().map(|z| z.id.into_inner()).collect()
}

#[tokio::test]
async fn the_order_of_the_query_is_kept_within_an_id() {
    let mut all = vec![sqlite().await];
    all.extend(pg("disabled_joins_order").await);
    for db in &all {
        let pk = if db.dialect() == Dialect::Sqlite {
            "INTEGER PRIMARY KEY"
        } else {
            "bigserial PRIMARY KEY"
        };
        for sql in [
            format!("CREATE TABLE djo_xes (id {pk})"),
            format!("CREATE TABLE djo_ys (id {pk}, x_id bigint NOT NULL)"),
            format!("CREATE TABLE djo_zs (id {pk}, y_id bigint NOT NULL, n integer NOT NULL)"),
            "INSERT INTO djo_xes (id) VALUES (1), (2)".to_owned(),
            "INSERT INTO djo_ys (id, x_id) VALUES (1, 1), (2, 1), (3, 2)".to_owned(),
            "INSERT INTO djo_zs (id, y_id, n) VALUES (1, 1, 5), (2, 1, 9), (3, 1, 1), (4, 2, 7), \
             (5, 2, 2), (6, 2, 3), (7, 3, 1)"
                .to_owned(),
        ] {
            raw::execute(&sql).run().on(db).await.unwrap();
        }
        let x = X::find(1).on(db).await.unwrap();
        let zs = || x.related(X::ozs);
        let by_n = || zs().order(Z::n);

        // Rails' own answers.
        assert_eq!(ids(&by_n().all().on(db).await.unwrap()), [5, 6, 4, 3, 1, 2]);
        let back = zs().reorder(Z::id.desc()).all().on(db).await.unwrap();
        assert_eq!(ids(&back), [6, 5, 4, 3, 2, 1]);
        let back = by_n().reverse_order().all().on(db).await.unwrap();
        assert_eq!(ids(&back), [4, 6, 5, 2, 1, 3]);
        assert_eq!(
            ids(&by_n().limit(4).all().on(db).await.unwrap()),
            [5, 6, 4, 3]
        );
        assert_eq!(
            by_n()
                .first()
                .on(db)
                .await
                .unwrap()
                .unwrap()
                .id
                .into_inner(),
            5
        );
        assert_eq!(
            zs().first().on(db).await.unwrap().unwrap().id.into_inner(),
            4
        );
        // The order is made in memory, so the statement asks for none.
        let (_, sent) = capture_queries(zs().first()).on(db).await;
        let last = sent.queries.last().unwrap();
        assert!(!format!("{last:?}").contains("ORDER BY"), "{last:?}");
        // Where Rails raises: the end of the same rows.
        assert_eq!(
            by_n().last().on(db).await.unwrap().unwrap().id.into_inner(),
            2
        );
        assert_eq!(
            zs().last().on(db).await.unwrap().unwrap().id.into_inner(),
            3
        );
        assert_eq!(ids(&by_n().last_n(2).on(db).await.unwrap()), [1, 2]);
        assert_eq!(
            by_n()
                .limit(4)
                .last()
                .on(db)
                .await
                .unwrap()
                .unwrap()
                .id
                .into_inner(),
            3
        );
        assert_eq!(
            by_n()
                .nth_last(1)
                .on(db)
                .await
                .unwrap()
                .unwrap()
                .id
                .into_inner(),
            1
        );
        // A window is over the same rows whatever reads it.
        let some = by_n().limit(4).select(Z::id).all().on(db).await.unwrap();
        assert_eq!(
            some.iter().map(|id| id.into_inner()).collect::<Vec<_>>(),
            [5, 6, 4, 3]
        );
        assert_eq!(zs().sum(Z::n).on(db).await.unwrap(), Some(27));

        // `eager_load` reads this owner's rows, in the same order.
        let eager = by_n().eager_load(Z::y).all().on(db).await.unwrap();
        assert_eq!(
            eager.iter().map(|z| z.id.into_inner()).collect::<Vec<_>>(),
            [5, 6, 4, 3, 1, 2]
        );
        // A walk by key misses none.
        let walked = std::sync::Mutex::new(Vec::new());
        zs().find_each(|z: Z| {
            walked.lock().unwrap().push(z.id.into_inner());
            async { Ok(()) }
        })
        .on(db)
        .await
        .unwrap();
        let walked = walked.into_inner().unwrap();
        assert_eq!(walked, [1, 2, 3, 4, 5, 6]);

        // A preload goes link by link too; an order on it is over all the rows.
        let xs = X::query()
            .includes(X::ozs)
            .order(X::id)
            .all()
            .on(db)
            .await
            .unwrap();
        assert_eq!(ids(xs[0].ozs()), [4, 5, 6, 1, 2, 3]);
        assert_eq!(ids(xs[1].ozs()), [7]);
        let xs = X::query()
            .includes(X::ozs.order(Z::n))
            .order(X::id)
            .all()
            .on(db)
            .await
            .unwrap();
        assert_eq!(ids(xs[0].ozs()), [3, 5, 6, 1, 4, 2]);

        // Inside another statement the links cannot be read first: refused, not dropped.
        let nested = Z::filter(Z::id.in_query(zs().select(Z::id)))
            .all()
            .on(db)
            .await;
        assert!(
            matches!(nested, Err(Error::Unsupported { .. })),
            "{nested:?}"
        );

        // Bulk writes reach this owner's rows alone.
        let n = zs().filter(Z::n.eq(1)).delete_all().on(db).await.unwrap();
        assert_eq!(n, 1);
        let n = zs()
            .change()
            .set(Z::n, 0)
            .update_all()
            .on(db)
            .await
            .unwrap();
        assert_eq!(n, 5);
        assert_eq!(Z::find(7).on(db).await.unwrap().n, 1);
        assert_eq!(by_n().limit(2).delete_all().on(db).await.unwrap(), 2);
        assert_eq!(zs().delete_all().on(db).await.unwrap(), 3);
        assert_eq!(ids(&Z::all().on(db).await.unwrap()), [7]);
    }
}
