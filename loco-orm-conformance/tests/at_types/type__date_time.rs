//! `type/date_time_test.rb`. `serialize_cast_value` is a method of Rails' `Type::DateTime`
//! object; the typed attribute has one cast-and-serialize path, so the row reads its result.
use loco_orm_conformance::models::Task;
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn type__date_time__test_datetime_seconds_precision_applied_to_timestamp() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    // `Task.create!(starting: ::Time.now)`: the instant has nanoseconds; the column keeps
    // microseconds, and the record `create!` answers must agree with the reloaded one.
    let p = Task::new()
        .set(Task::starting, chrono::Utc::now().naive_utc())
        .create()
        .on(&tx)
        .await
        .unwrap_or_else(|e| panic!("create: {e}"));
    let reloaded = Task::find(p.id)
        .on(&tx)
        .await
        .unwrap_or_else(|e| panic!("find: {e}"));
    let (Some(created), Some(stored)) = (p.starting, reloaded.starting) else {
        panic!("starting is unset");
    };
    // Rails compares the two `usec` values; the instants are equal when those are.
    check_instants("L11", Instants::Equal, created, stored);
}

#[tokio::test]
async fn type__date_time__test_serialize_cast_value_is_equivalent_to_serialize_after_cast() {
    use loco_orm::attributes::{Typed, ValueType};
    use loco_orm::types::{AttributeInput, DateTimeAttr};
    let _cx = Cx::new(&[]).await;
    // `Type::DateTime.new(precision: 1).cast("1999-12-31 12:34:56.789 -1000")`: the instant in UTC, cut to one
    // fractional digit.
    let ty = Typed::<DateTimeAttr<1>>::default();
    let value = ty.cast("1999-12-31 12:34:56.789 -1000".into()).unwrap();
    let time = |input: AttributeInput| match input {
        AttributeInput::Time(time) => Some(time.and_utc()),
        _ => None,
    };
    // `assert_equal type.serialize(value), type.serialize_cast_value(value)`: both are the recorded one.
    let serialized = time(ty.serialize_value(value.clone()).unwrap());
    let of_cast = time(ty.serialize_cast_value(value).unwrap());
    check("L18", &(of_cast == serialized).then_some(of_cast));
}
