//! `MIN`/`MAX` over a boolean column on PostgreSQL. PostgreSQL has no `min(boolean)` or
//! `max(boolean)` (`bool_and`/`bool_or` are the aggregates), so Rails' `minimum`/`maximum` raise
//! `ActiveRecord::StatementInvalid` (`PG::UndefinedFunction`, 42883). Loco must raise the same
//! database error and never invent a value. SQLite has no such restriction (0/1) and is not tested.

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::prelude::*;
use loco_orm::raw;

#[model(table_name = "r2_bool_flags")]
pub struct Flag {
    pub id: Id<Flag>,
    pub on: bool,
}

#[tokio::test]
async fn pg_boolean_min_max_raise_undefined_function() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("r2_bool_minmax: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    raw::execute("DROP TABLE IF EXISTS r2_bool_flags")
        .run()
        .on(&db)
        .await?;
    raw::execute("CREATE TABLE r2_bool_flags (id bigserial PRIMARY KEY, \"on\" boolean NOT NULL)")
        .run()
        .on(&db)
        .await?;
    Flag::new().set(Flag::on, true).create().on(&db).await?;
    Flag::new().set(Flag::on, false).create().on(&db).await?;

    for (name, got) in [
        ("maximum", Flag::query().maximum(Flag::on).on(&db).await),
        ("minimum", Flag::query().minimum(Flag::on).on(&db).await),
    ] {
        match got {
            Err(Error::Database(e)) => {
                assert_eq!(e.code.as_deref(), Some("42883"), "{name}: {e:?}");
                assert!(
                    e.message.contains("does not exist"),
                    "{name}: {}",
                    e.message
                );
            }
            other => panic!("{name} over a boolean must be a 42883 database error, got {other:?}"),
        }
    }
    raw::execute("DROP TABLE r2_bool_flags")
        .run()
        .on(&db)
        .await?;
    Ok(())
}
