//! `persistence_test.rb` rows left at na(R03) (unit XP, D3506): `update_all(col: Arel.sql(..))` is a
//! typed changeset whose value is `sql::raw_expr`.

use loco_orm::sql::raw_expr;
use loco_orm_conformance::models::People;
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn persistence__test_update_all_with_custom_sql_as_value() {
    let cx = Cx::new(&["people", "cars"]).await;
    let tx = cx.tx().await;
    let michael = People::query()
        .filter(People::first_name.eq("Michael"))
        .take(&tx)
        .await
        .unwrap()
        .unwrap();
    michael
        .clone()
        .change()
        .cars_count(0)
        .update(&tx)
        .await
        .unwrap();
    // `Person.update_all(cars_count: Arel.sql("select count(*) from cars where cars.person_id = people.id"))`
    People::query()
        .all_rows()
        .change()
        .cars_count(raw_expr::<i32>(
            "select count(*) from cars where cars.person_id = people.id",
        ))
        .update_all(&tx)
        .await
        .unwrap();
    let reloaded = People::find(michael.id, &tx).await.unwrap();
    check("L998", &reloaded.cars_count);
}
