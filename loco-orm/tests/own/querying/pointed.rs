//! Records and relations as conditions, and the parts of a query compared or taken off.
use super::*;

#[tokio::test]
async fn a_record_stands_for_its_key() {
    for db in shops("own_qp_record").await {
        let shops = Shop::query().order(Shop::id).all().on(&db).await.unwrap();
        let (north, south) = (&shops[0], &shops[1]);
        let count = |query: Query<Item>| {
            let db = &db;
            async move { query.count().on(db).await.unwrap() }
        };
        assert_eq!(count(Item::filter(Item::shop_id.eq(north))).await, 2);
        assert_eq!(count(Item::filter(Item::shop_id.in_list([south]))).await, 1);
        let any = Item::shop.is_any([north, south]).unwrap();
        assert_eq!(count(Item::filter(any)).await, 3);
        let none: [&Shop; 0] = [];
        let any = Item::shop.is_any(none).unwrap();
        assert_eq!(count(Item::filter(any)).await, 0);
        assert_eq!(count(Item::filter(Item::shop.is_null().unwrap())).await, 0);
        let low = Item::shop.in_query(Shop::filter(Shop::rank.lt(0)));
        assert_eq!(count(Item::filter(low.unwrap())).await, 1);
    }
}

#[tokio::test]
async fn a_loaded_query_can_be_read_again() {
    for db in shops("own_qp_reload").await {
        let mut loaded = Shop::filter(Shop::rank.gt(0)).load().on(&db).await.unwrap();
        run(&db, "UPDATE shops SET rank = 5").await;
        assert_eq!(loaded.size(), 1);
        assert_eq!(loaded.reload().on(&db).await.unwrap().size(), 2);
        assert_eq!(loaded.size(), 2);
    }
}

#[tokio::test]
async fn a_change_of_many_rows_adds_to_a_column() {
    for db in shops("own_qp_add").await {
        let change = Shop::filter(Shop::name.eq("South")).change();
        let change = change.add(Shop::rank, -3).unwrap();
        assert_eq!(change.update_all().on(&db).await.unwrap(), 1);
        let ranks = Shop::query().order(Shop::id).pluck(Shop::rank);
        assert_eq!(ranks.on(&db).await.unwrap(), [1, -5]);
    }
}

#[test]
fn queries_that_differ_in_their_conditions_alone_combine() {
    let by_name = || Shop::query().order(Shop::name);
    assert!(by_name().structurally_compatible(&by_name().filter(Shop::rank.gt(0))));
    assert!(!by_name().structurally_compatible(&Shop::query().order(Shop::rank)));
    // What the other has none of is no difference, as in Rails; what it has and this one has not is.
    assert!(by_name().structurally_compatible(&Shop::query()));
    // An order given twice orders no differently.
    let twice = by_name().order(Shop::name).filter(Shop::rank.gt(0));
    assert!(by_name().structurally_compatible(&twice));
    let either = twice.or(by_name().filter(Shop::rank.lt(0)));
    either.to_sql(Dialect::Sqlite).unwrap();
}

#[test]
fn no_condition_replaces_every_condition() {
    let query = Shop::filter(Shop::rank.gt(0)).filter(Shop::name.eq("North"));
    let sql = query
        .rewhere(None::<Cond<Shop>>)
        .to_sql(Dialect::Sqlite)
        .unwrap();
    assert!(!sql.contains("WHERE"), "{sql}");
}
