//! `type/date_time_test.rb`. `serialize_cast_value` is a method of Rails' `Type::DateTime`
//! object (R04); only the model round trip is a row.
use loco_orm_conformance::models::Task;
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn type__date_time__test_datetime_seconds_precision_applied_to_timestamp() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    // `Task.create!(starting: ::Time.now)`: the instant has nanoseconds; the column keeps
    // microseconds, and the record `create!` answers must agree with the reloaded one.
    let p = Task::new()
        .starting(chrono::Utc::now().naive_utc())
        .create(&tx)
        .await
        .unwrap_or_else(|e| panic!("create: {e}"));
    let reloaded = Task::find(p.id, &tx)
        .await
        .unwrap_or_else(|e| panic!("find: {e}"));
    let (Some(created), Some(stored)) = (p.starting, reloaded.starting) else {
        panic!("starting is unset");
    };
    // Rails compares the two `usec` values; the instants are equal when those are.
    check_instants("L11", Instants::Equal, created, stored);
}
