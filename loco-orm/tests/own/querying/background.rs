//! `load_async` where the background is not used.
use loco_orm::ConnectOptions;

use super::*;

#[tokio::test]
async fn in_a_transaction_the_rows_are_those_of_the_call() {
    for db in shops("own_qb_tx").await {
        let tx = db.begin().await.unwrap();
        let mut later = Shop::query().load_async().on(&tx).await.unwrap();
        assert!(later.is_scheduled());
        assert!(!later.is_background());
        Shop::query()
            .all_rows()
            .change()
            .set(Shop::rank, 9)
            .update_all()
            .on(&tx)
            .await
            .unwrap();
        let ranks = later.pluck(Shop::rank).await.unwrap();
        assert!(!ranks.contains(&9), "{ranks:?}");
        assert!(!later.is_scheduled());
        tx.rollback().await.unwrap();
    }
}

#[tokio::test]
async fn a_pool_can_keep_its_queries_in_the_foreground() {
    for options in targets("own_qb_off").await {
        let options: ConnectOptions = options.async_queries(false);
        let db = Db::connect_with(options).await.unwrap();
        assert!(!db.async_enabled());
        run(
            &db,
            "CREATE TABLE shops (id bigint, name text, rank bigint)",
        )
        .await;
        let mut rows = Shop::query().load_async().on(&db).await.unwrap();
        assert!(!rows.is_scheduled() && !rows.is_background());
        assert!(rows.get().await.unwrap().is_empty());
        let count = Shop::query().count_async().on(&db).await.unwrap();
        assert!(!count.is_scheduled());
        assert_eq!(count.wait().await.unwrap(), 0);
    }
}
