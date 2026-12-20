//! The schema dumper's `type_cast_for_schema` for ranges and uuids (D1990): a range default dumps
//! as the `PgRange` that builds it, not as raw SQL, and a uuid key or default keeps its
//! database-made default. The live run needs `ORM_PG_URL`.

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::migrate::DumpOptions;
use loco_orm::prelude::*;
use loco_orm::raw;

#[tokio::test]
async fn range_and_uuid_defaults_dump_as_values() -> Result<()> {
    let Ok(url) = crate::common::pg_test_url() else {
        eprintln!("be_dump_pg_range_uuid: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    for sql in [
        "DROP TABLE IF EXISTS be_dump_ranges",
        "CREATE TABLE be_dump_ranges (\
           id uuid PRIMARY KEY DEFAULT gen_random_uuid(), \
           v1 uuid DEFAULT uuid_in('a0eebc99-9c0b-4ef8-bb6d-6bb9bd380a11'), \
           i_ex int4range DEFAULT '[1,10)', \
           i_in int4range DEFAULT '[1,10]', \
           i_big int8range DEFAULT '[1,10)', \
           i_from int4range DEFAULT '[1,)', \
           i_to int4range DEFAULT '(,10)', \
           i_all int4range DEFAULT '(,)', \
           i_empty int4range DEFAULT 'empty', \
           n numrange DEFAULT '[1.5,2.25)', \
           d daterange DEFAULT '[2024-01-01,2025-01-01)', \
           d_inf daterange DEFAULT '[2024-01-01,infinity)', \
           ts tsrange DEFAULT '[2024-01-01 00:00:00,2025-01-01 12:30:45.5)', \
           tz tstzrange DEFAULT '[2024-01-01 00:00:00+00,2025-01-01 00:00:00+00)', \
           expr int4range DEFAULT int4range(1, 5))",
    ] {
        raw::execute(sql).run().on(&db).await?;
    }
    let dump = db
        .dump_schema(&DumpOptions::new().only(&["be_dump_ranges"]))
        .await?
        .render();
    let line = |col: &str| {
        dump.lines()
            .find(|l| l.contains(&format!("(\"{col}\")")))
            .unwrap_or_else(|| panic!("no {col} in\n{dump}"))
            .trim()
            .to_owned()
    };
    let default = |col: &str| {
        let l = line(col);
        l.split_once(".null()")
            .map_or_else(|| l.clone(), |(_, rest)| rest.to_owned())
    };
    // test_schema_dump_with_uuid / pk_and_sequence: the database makes the key.
    assert_eq!(
        line("id"),
        "t.uuid(\"id\").primary_key().default_sql(\"gen_random_uuid()\");"
    );
    assert!(line("v1").contains(".default_sql(\"uuid_in('a0eebc99-9c0b-4ef8-bb6d-6bb9bd380a11'"));
    // Rails `1...10`, `1..10` (the server canonicalises an integer range to `[a,b)`).
    let p = "loco_orm::pg::PgRange::";
    assert_eq!(
        default("i_ex"),
        format!(".default({p}<i32>::from(1_i32..10_i32));")
    );
    assert_eq!(
        default("i_in"),
        format!(".default({p}<i32>::from(1_i32..11_i32));")
    );
    assert_eq!(
        default("i_big"),
        format!(".default({p}<i64>::from(1_i64..10_i64));")
    );
    // `1..nil`, `nil..10`, `nil..nil` and an empty range.
    assert_eq!(
        default("i_from"),
        format!(".default({p}<i32>::from(1_i32..));")
    );
    assert_eq!(
        default("i_to"),
        format!(".default({p}<i32>::from(..10_i32));")
    );
    assert_eq!(default("i_all"), format!(".default({p}<i32>::from(..));"));
    assert_eq!(default("i_empty"), format!(".default({p}<i32>::empty());"));
    assert!(default("n")
        .contains("loco_orm::Decimal::new(15_i64, 1)..loco_orm::Decimal::new(225_i64, 2)"));
    // Dates and timestamps; an infinite bound makes the element `Infinitable`.
    assert!(default("d").contains(
        "Date::from_ymd_opt(2024, 1, 1).expect(\"date\")..loco_orm::Date::from_ymd_opt(2025, 1, 1)"
    ));
    assert!(default("d_inf")
        .contains("Infinitable<loco_orm::Date>>::from(loco_orm::pg::Infinitable::Finite("));
    assert!(default("d_inf").contains("..loco_orm::pg::Infinitable::Infinity)"));
    assert!(default("ts").contains("and_hms_micro_opt(12, 30, 45, 500000)"));
    assert!(default("tz").contains(".and_utc()..loco_orm::Date::from_ymd_opt(2025, 1, 1)"));
    // A default that is an expression, not a value, stays SQL.
    assert!(default("expr").contains(".default_sql(\"int4range(1, 5)\")"));

    // The spelled values are the ones the database holds.
    use loco_orm::pg::{Infinitable, PgRange};
    let _: PgRange<i32> = PgRange::<i32>::from(1_i32..10_i32);
    let _ = PgRange::<Infinitable<loco_orm::Date>>::from(
        Infinitable::Finite(loco_orm::Date::from_ymd_opt(2024, 1, 1).expect("date"))
            ..Infinitable::Infinity,
    );
    raw::execute("DROP TABLE be_dump_ranges")
        .run()
        .on(&db)
        .await?;
    Ok(())
}
