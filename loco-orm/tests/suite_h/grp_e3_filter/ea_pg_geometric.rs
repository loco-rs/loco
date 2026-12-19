//! PostgreSQL geometric types (unit EA, D707): Rails `adapters/postgresql/geometric_test.rb`.
//!
//! The typed values (`Point`, `Line`, `LSeg`, `Box2D`, `Path`, `Polygon`, `Circle`) are native
//! tests like `py_pg_xml`: no oracle trace is recorded for them. PostgreSQL runs when `ORM_PG_URL`
//! is set; the text forms and the SQLite refusal are in `sr_pg_shapes`.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use super::scratch;
use loco_orm::migrate::reflect::PgKind;
use loco_orm::migrate::{Change, DumpOptions, Migrations, Migrator, Schema};
use loco_orm::pg::*;
use loco_orm::prelude::*;
use loco_orm::raw;

static LOCK: scratch::Serial = scratch::Serial::new("ea_pg_geometric_LOCK");

#[model(table_name = "ea_points")]
pub struct Pt {
    pub id: Id<Pt>,
    pub x: Option<Point>,
    pub y: Option<Point>,
    pub z: Option<Point>,
    pub array_of_points: Option<Vec<Point>>,
}

#[model(table_name = "ea_geometrics")]
pub struct Geo {
    pub id: Id<Geo>,
    pub a_line_segment: Option<LSeg>,
    pub a_box: Option<Box2D>,
    pub a_path: Option<Path>,
    pub a_polygon: Option<Polygon>,
    pub a_circle: Option<Circle>,
}

#[model(table_name = "ea_lines")]
pub struct Ln {
    pub id: Id<Ln>,
    pub a_line: Option<Line>,
}

struct Step(fn(&mut Schema));
impl Change for Step {
    fn change(&self, s: &mut Schema) {
        (self.0)(s);
    }
}

/// Drops the tables, forgets the version, and runs `f` as the test's `setup`.
async fn setup(
    version: i64,
    tables: &[&str],
    f: fn(&mut Schema),
) -> Option<(Db, scratch::SerialGuard)> {
    let guard = LOCK.lock().await;
    let Ok(url) = crate::common::pg_test_url() else {
        eprintln!("ea_pg_geometric: ORM_PG_URL is not set; the Postgres run is skipped");
        return None;
    };
    let db = Db::connect(&url).await.unwrap();
    for t in tables {
        raw::execute(&format!("DROP TABLE IF EXISTS {t}"))
            .run()
            .on(&db)
            .await
            .unwrap();
    }
    let _ = raw::execute(&format!(
        "DELETE FROM schema_migrations WHERE version = '{version}'"
    ))
    .run()
    .on(&db)
    .await;
    Migrator::new(&db, Migrations::new().add(version, "step", Step(f)))
        .up()
        .await
        .unwrap();
    Some((db, guard))
}

async fn drop_tables(db: &Db, tables: &[&str]) {
    for t in tables {
        raw::execute(&format!("DROP TABLE IF EXISTS {t}"))
            .run()
            .on(db)
            .await
            .unwrap();
    }
}

fn points_table(s: &mut Schema) {
    s.create_table("ea_points", |t| {
        t.id();
        t.point("x").null();
        t.point("y").default_sql("'(12.2,13.3)'").null();
        t.point("z").default_sql("'(14.4,15.5)'").null();
        t.point("array_of_points").null();
        t.point("legacy_x").null();
        t.point("legacy_y").default_sql("'(12.2,13.3)'").null();
        t.point("legacy_z").default_sql("'(14.4,15.5)'").null();
    });
}

async fn text_of(db: &Db, table: &str, column: &str, id: i64) -> String {
    raw::query::<(String,)>(&format!(
        "SELECT {column}::text FROM {table} WHERE id = {id}"
    ))
    .one()
    .on(db)
    .await
    .unwrap()
    .0
}

#[tokio::test]
async fn point_columns_defaults_dump() {
    let Some((db, _g)) = setup(20_250_100_000_001, &["ea_points"], points_table).await else {
        return;
    };
    // test_column / test_legacy_column: `point`, not an array.
    for name in ["x", "legacy_x"] {
        let col = db
            .schema()
            .column("ea_points", name)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(col.pg_kind(), Some(PgKind::Point));
        assert_eq!(col.sql_type, "point");
        assert!(!col.array);
    }
    // test_default / test_legacy_default: the column default and a new row.
    let row = Pt::new().create().on(&db).await.unwrap();
    let row = Pt::find(row.id).on(&db).await.unwrap();
    assert_eq!(row.y, Some(Point::new(12.2, 13.3)));
    assert_eq!(row.z, Some(Point::new(14.4, 15.5)));
    assert_eq!(row.x, None);
    let legacy =
        raw::query::<(String, String)>("SELECT legacy_y::text, legacy_z::text FROM ea_points")
            .one()
            .on(&db)
            .await
            .unwrap();
    assert_eq!(legacy, ("(12.2,13.3)".to_owned(), "(14.4,15.5)".to_owned()));
    // test_schema_dumping / test_legacy_schema_dumping.
    let dump = db
        .dump_schema(&DumpOptions::new().only(&["ea_points"]))
        .await
        .unwrap()
        .render();
    assert!(dump.contains("t.point(\"x\")"), "{dump}");
    assert!(dump.contains("t.point(\"legacy_x\")"), "{dump}");
    assert!(dump.contains("default_sql(\"'(12.2,13.3)'\")"), "{dump}");
    assert!(dump.contains("default_sql(\"'(14.4,15.5)'\")"), "{dump}");
    drop_tables(&db, &["ea_points"]).await;
}

/// `PostgresqlPoint.new(x: {x: 1, y: 2}, y: {"x" => 3, "y" => 4})`: a `{x, y}` struct literal and
/// the tuple form both assign to a point column.
#[tokio::test]
async fn hash_assignment() {
    let Some((db, _g)) = setup(20_250_100_000_011, &["ea_points"], points_table).await else {
        return;
    };
    let p = Pt::new()
        .set(Pt::x, Point { x: 1.0, y: 2.0 })
        .set(Pt::y, Point::from((3.0, 4.0)))
        .create()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(p.x, Some(Point::new(1.0, 2.0)));
    assert_eq!(p.y, Some(Point::new(3.0, 4.0)));
    let again = Pt::find(p.id).on(&db).await.unwrap();
    assert_eq!((again.x, again.y), (p.x, p.y));
}

#[tokio::test]
async fn point_values() {
    let Some((db, _g)) = setup(20_250_100_000_001, &["ea_points"], points_table).await else {
        return;
    };
    // test_roundtrip (and legacy): `[10, 25.2]` is a point, then replaced and reloaded.
    let made = Pt::new()
        .set(Pt::x, Point::from([10.0, 25.2]))
        .create()
        .on(&db)
        .await
        .unwrap();
    let rec = Pt::query().sole().on(&db).await.unwrap();
    assert_eq!(rec.x, Some(Point::new(10.0, 25.2)));
    let rec = rec
        .change()
        .set(Pt::x, Point::new(1.1, 2.2))
        .update()
        .on(&db)
        .await
        .unwrap();
    let rec = Pt::find(rec.id).on(&db).await.unwrap();
    assert_eq!(rec.x, Some(Point::new(1.1, 2.2)));
    // test_mutation (and legacy): change one coordinate of the loaded point, save, reload;
    // nothing is left changed.
    let mut moved = Point::new(10.0, 20.0);
    let p = Pt::new().set(Pt::x, moved).create().on(&db).await.unwrap();
    moved.y = 25.0;
    let p = p.change().set(Pt::x, moved).update().on(&db).await.unwrap();
    let p = Pt::find(p.id).on(&db).await.unwrap();
    assert_eq!(p.x, Some(Point::new(10.0, 25.0)));
    assert!(!p.clone().change().has_changes_to_save());
    // test_array_assignment, test_string_assignment, test_empty_string_assignment.
    assert_eq!(Point::from([1.0, 2.0]), Point::new(1.0, 2.0));
    assert_eq!("(1, 2)".parse::<Point>().unwrap(), Point::new(1.0, 2.0));
    assert_eq!(parse_blank_as_none::<Point>("").unwrap(), None);
    // test_array_of_points_round_trip (`point[]` column).
    raw::execute(
        "ALTER TABLE ea_points DROP COLUMN array_of_points, ADD COLUMN array_of_points point[]",
    )
    .run()
    .on(&db)
    .await
    .unwrap();
    let want = vec![
        Point::new(1.0, 2.0),
        Point::new(2.0, 3.0),
        Point::new(3.0, 4.0),
    ];
    let a = Pt::new()
        .set(Pt::array_of_points, want.clone())
        .create()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(a.array_of_points.as_ref(), Some(&want));
    let a = Pt::find(a.id).on(&db).await.unwrap();
    assert_eq!(a.array_of_points, Some(want));
    let _ = made;
    drop_tables(&db, &["ea_points"]).await;
}

#[tokio::test]
async fn geometric_types_text_and_dump() {
    let Some((db, _g)) = setup(20_250_100_000_002, &["ea_geometrics"], |s| {
        s.create_table("ea_geometrics", |t| {
            t.id();
            t.lseg("a_line_segment").null();
            t.box_("a_box").null();
            t.path("a_path").null();
            t.polygon("a_polygon").null();
            t.circle("a_circle").null();
        });
    })
    .await
    else {
        return;
    };
    // test_geometric_types: the text forms parse and PostgreSQL stores its canonical text.
    let g = Geo::new()
        .set(
            Geo::a_line_segment,
            "(2.0, 3), (5.5, 7.0)".parse::<LSeg>().unwrap(),
        )
        .set(Geo::a_box, "2.0, 3, 5.5, 7.0".parse::<Box2D>().unwrap())
        .set(
            Geo::a_path,
            "[(2.0, 3), (5.5, 7.0), (8.5, 11.0)]"
                .parse::<Path>()
                .unwrap(),
        )
        .set(
            Geo::a_polygon,
            "((2.0, 3), (5.5, 7.0), (8.5, 11.0))"
                .parse::<Polygon>()
                .unwrap(),
        )
        .set(Geo::a_circle, "<(5.3, 10.4), 2>".parse::<Circle>().unwrap())
        .create()
        .on(&db)
        .await
        .unwrap();
    let id = *g.id.get();
    assert_eq!(
        text_of(&db, "ea_geometrics", "a_line_segment", id).await,
        "[(2,3),(5.5,7)]"
    );
    assert_eq!(
        text_of(&db, "ea_geometrics", "a_box", id).await,
        "(5.5,7),(2,3)"
    );
    assert_eq!(
        text_of(&db, "ea_geometrics", "a_path", id).await,
        "[(2,3),(5.5,7),(8.5,11)]"
    );
    assert_eq!(
        text_of(&db, "ea_geometrics", "a_polygon", id).await,
        "((2,3),(5.5,7),(8.5,11))"
    );
    assert_eq!(
        text_of(&db, "ea_geometrics", "a_circle", id).await,
        "<(5.3,10.4),2>"
    );
    let h = Geo::find(g.id).on(&db).await.unwrap();
    assert_eq!(h.a_box.unwrap().upper_right, Point::new(5.5, 7.0));
    // test_alternative_format.
    let g = Geo::new()
        .set(
            Geo::a_line_segment,
            "((2.0, 3), (5.5, 7.0))".parse::<LSeg>().unwrap(),
        )
        .set(Geo::a_box, "(2.0, 3), (5.5, 7.0)".parse::<Box2D>().unwrap())
        .set(
            Geo::a_path,
            "((2.0, 3), (5.5, 7.0), (8.5, 11.0))"
                .parse::<Path>()
                .unwrap(),
        )
        .set(
            Geo::a_polygon,
            "2.0, 3, 5.5, 7.0, 8.5, 11.0".parse::<Polygon>().unwrap(),
        )
        .set(Geo::a_circle, "((5.3, 10.4), 2)".parse::<Circle>().unwrap())
        .create()
        .on(&db)
        .await
        .unwrap();
    let id = *g.id.get();
    assert_eq!(
        text_of(&db, "ea_geometrics", "a_line_segment", id).await,
        "[(2,3),(5.5,7)]"
    );
    assert_eq!(
        text_of(&db, "ea_geometrics", "a_box", id).await,
        "(5.5,7),(2,3)"
    );
    assert_eq!(
        text_of(&db, "ea_geometrics", "a_path", id).await,
        "((2,3),(5.5,7),(8.5,11))"
    );
    assert_eq!(
        text_of(&db, "ea_geometrics", "a_polygon", id).await,
        "((2,3),(5.5,7),(8.5,11))"
    );
    assert_eq!(
        text_of(&db, "ea_geometrics", "a_circle", id).await,
        "<(5.3,10.4),2>"
    );
    // test_geometric_function: `[ ]` is an open path, `( )` a closed one.
    raw::execute("DELETE FROM ea_geometrics")
        .run()
        .on(&db)
        .await
        .unwrap();
    Geo::new()
        .set(
            Geo::a_path,
            "[(2.0, 3), (5.5, 7.0), (8.5, 11.0)]"
                .parse::<Path>()
                .unwrap(),
        )
        .create()
        .on(&db)
        .await
        .unwrap();
    Geo::new()
        .set(
            Geo::a_path,
            "((2.0, 3), (5.5, 7.0), (8.5, 11.0))"
                .parse::<Path>()
                .unwrap(),
        )
        .create()
        .on(&db)
        .await
        .unwrap();
    let open = raw::query::<(bool,)>("SELECT isopen(a_path) FROM ea_geometrics ORDER BY id")
        .all()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(open, vec![(true,), (false,)]);
    let closed = raw::query::<(bool,)>("SELECT isclosed(a_path) FROM ea_geometrics ORDER BY id")
        .all()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(closed, vec![(false,), (true,)]);
    // test_schema_dumping.
    let dump = db
        .dump_schema(&DumpOptions::new().only(&["ea_geometrics"]))
        .await
        .unwrap()
        .render();
    for line in [
        "t.lseg(\"a_line_segment\")",
        "t.box_(\"a_box\")",
        "t.path(\"a_path\")",
        "t.polygon(\"a_polygon\")",
        "t.circle(\"a_circle\")",
    ] {
        assert!(dump.contains(line), "{line} in {dump}");
    }
    drop_tables(&db, &["ea_geometrics"]).await;
}

#[tokio::test]
async fn line_type() {
    let Some((db, _g)) = setup(20_250_100_000_003, &["ea_lines"], |s| {
        s.create_table("ea_lines", |t| {
            t.id();
            t.line("a_line").null();
        });
    })
    .await
    else {
        return;
    };
    // test_geometric_line_type.
    let g = Ln::new()
        .set(Ln::a_line, "{2.0, 3, 5.5}".parse::<Line>().unwrap())
        .create()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(
        text_of(&db, "ea_lines", "a_line", *g.id.get()).await,
        "{2,3,5.5}"
    );
    // test_alternative_format_line_type: two points.
    let g = Ln::new()
        .set(Ln::a_line, "(2.0, 3), (4.0, 6.0)".parse::<Line>().unwrap())
        .create()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(
        text_of(&db, "ea_lines", "a_line", *g.id.get()).await,
        "{1.5,-1,0}"
    );
    // test_schema_dumping_for_line_type.
    let dump = db
        .dump_schema(&DumpOptions::new().only(&["ea_lines"]))
        .await
        .unwrap()
        .render();
    assert!(dump.contains("t.line(\"a_line\")"), "{dump}");
    drop_tables(&db, &["ea_lines"]).await;
}

#[tokio::test]
async fn creating_columns_of_each_type() {
    let Some((db, _g)) = setup(20_250_100_000_004, &["ea_testings"], |s| {
        s.create_table("ea_testings", |t| {
            t.point("foo_point").null();
            t.line("foo_line").null();
            t.lseg("foo_lseg").null();
            t.box_("foo_box").null();
            t.path("foo_path").null();
            t.polygon("foo_polygon").null();
            t.circle("foo_circle").null();
        });
    })
    .await
    else {
        return;
    };
    for (name, kind) in [
        ("foo_point", PgKind::Point),
        ("foo_line", PgKind::Line),
        ("foo_lseg", PgKind::LSeg),
        ("foo_box", PgKind::Box),
        ("foo_path", PgKind::Path),
        ("foo_polygon", PgKind::Polygon),
        ("foo_circle", PgKind::Circle),
    ] {
        let col = db.schema().column("ea_testings", name).await.unwrap();
        assert_eq!(col.and_then(|c| c.pg_kind()), Some(kind), "{name}");
    }
    drop_tables(&db, &["ea_testings"]).await;
}
