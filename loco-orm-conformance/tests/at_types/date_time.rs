//! `date_time_test.rb`: a column holds one UTC instant. The rows that assign text are in `r04.rs`.
use loco_orm::zone::TimeZone;
use loco_orm_conformance::models::Task;
use loco_orm_conformance::oracle::Dialect;
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn date_time__test_high_precision_current_timestamp() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    // `conn.high_precision_current_timestamp`: the database's own clock at microsecond (PostgreSQL) or millisecond (SQLite)
    // precision. loco-orm has no name for it, so the expression is the one Rails' adapter answers.
    let current_timestamp = match cx.dialect() {
        Dialect::Postgres => "(CURRENT_TIMESTAMP AT TIME ZONE 'UTC')",
        Dialect::Sqlite => "STRFTIME('%Y-%m-%d %H:%M:%f', 'NOW')",
    };
    let task = Task::new()
        .create()
        .on(&tx)
        .await
        .unwrap_or_else(|e| panic!("create: {e}"));
    // `Task.select(current_timestamp => :starting).find(task.id)`
    let starting = Task::filter(Task::id.eq(task.id))
        .select(loco_orm::sql::raw_expr::<chrono::NaiveDateTime>(
            current_timestamp,
        ))
        .one()
        .on(&tx)
        .await
        .unwrap_or_else(|e| panic!("select: {e}"))
        .unwrap_or_else(|| panic!("no `starting`"));
    check_in_delta("L26", chrono::Utc::now().naive_utc(), starting, 1.0);
}

#[tokio::test]
async fn date_time__test_saves_both_date_and_time() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    // `DateTime.civil(1807, 2, 10, 15, 30, 45, <the offset New York had then>)`: a local time, stored as its instant.
    let new_york = TimeZone::named("America/New_York").unwrap_or_else(|e| panic!("zone: {e:?}"));
    let now = new_york
        .local(1807, 2, 10, 15, 30, 45)
        .unwrap_or_else(|| panic!("date"))
        .utc()
        .naive_utc();
    let task = Task::new()
        .set(Task::starting, now)
        .create()
        .on(&tx)
        .await
        .unwrap_or_else(|e| panic!("create: {e}"));
    let found = Task::find(task.id)
        .on(&tx)
        .await
        .unwrap_or_else(|e| panic!("find: {e}"));
    check("L42", &found.starting);
}

/// `tasks` with `starting` as an instant (a `Timestamp`, not a wall time).
#[model(table_name = "tasks")]
pub struct LocalTask {
    pub id: Id<LocalTask>,
    pub starting: Option<Timestamp>,
}

/// `DateTime.civil(2017, 3, 1, 12, 0, 0)` assigned under `default_timezone :local` is the same instant when read
/// back from the draft and from the row (`Cx::in_zone` opens a `:local` connection in New York).
#[tokio::test]
async fn date_time__test_assign_in_local_timezone() {
    let cx = Cx::in_zone(&[], "America/New_York").await;
    let tx = cx.tx().await;
    let now = chrono::NaiveDate::from_ymd_opt(2017, 3, 1)
        .and_then(|d| d.and_hms_opt(12, 0, 0))
        .unwrap_or_default()
        .and_utc();
    let task = LocalTask::new().set(LocalTask::starting, now);
    check("L79", &task.attribute(LocalTask::starting));
    // The same instant comes back from the row.
    let task = task.create().on(&tx).await.unwrap();
    let reloaded = LocalTask::find(task.id).on(&tx).await.unwrap();
    if reloaded.starting != Some(now) {
        panic!("the row has another instant: {:?}", reloaded.starting);
    }
}
