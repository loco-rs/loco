//! Unit KQ (D251): `insert_all_test.rb` rows over `Cart`, whose Rails key `[:shop_id, :id]` names the
//! columns in another order than the table's (`id, shop_id`).
use loco_orm_conformance::ar::kq::KqCart;
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn insert_all__test_insert_all_and_upsert_all_works_with_composite_primary_keys_when_unique_by_is_provided(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let before = KqCart::query().count(&tx).await.unwrap();
    // `Cart.insert_all [{ id: 1, shop_id: 1, title: "My cart" }], unique_by: [:shop_id, :id]`
    KqCart::insert_many([KqCart::new().id(1).shop_id(1).title("My cart")])
        .on_conflict_ignore()
        .run(&tx)
        .await
        .unwrap();
    // `Cart.upsert_all [{ id: 3, shop_id: 2, title: "My other cart" }], unique_by: [:shop_id, :id]`
    KqCart::upsert(KqCart::new().id(3).shop_id(2).title("My other cart"))
        .on_conflict((KqCart::shop_id, KqCart::id))
        .update_all_columns()
        .run(&tx)
        .await
        .unwrap();
    let after = KqCart::query().count(&tx).await.unwrap();
    check("L279", &(after - before));
}

#[tokio::test]
async fn insert_all__test_insert_all_bang_does_not_require_unique_index() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let before = KqCart::query().count(&tx).await.unwrap();
    // `Cart.insert_all! [{ id: 2, shop_id: 1, title: "My cart" }]`
    KqCart::insert_many([KqCart::new().id(2).shop_id(1).title("My cart")])
        .run(&tx)
        .await
        .unwrap();
    let after = KqCart::query().count(&tx).await.unwrap();
    check("L289", &(after - before));
}
