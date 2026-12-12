//! `adapters/postgresql/geometric_test.rb` (D707): the PostgreSQL geometric types, checked against the recorded Rails
//! values. Rails reads `point` as an `ActiveRecord::Point` (recorded opaque: compared through `check_held`) and its
//! `:legacy_point` attributes as `[x, y]` arrays of the same column; loco-orm reads both as the typed `Point` (D707),
//! so the legacy rows serialise that `Point` as `[x, y]`. `lseg`/`box`/`path`/`polygon`/`circle`/`line` come back to
//! Rails as PostgreSQL's text; the port reads the stored value's text (`::text`).
#![allow(non_snake_case)]

use loco_orm::pg::{parse_blank_as_none, Box2D, Circle, LSeg, Line, Path, Point, Polygon};
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm_conformance::mig::Mig;
use loco_orm_conformance::oracle::{check_held, check_match, rails_skipped};
use loco_orm_conformance::prelude::*;
use serde_json::{json, Value};

// ---- PostgresqlPointTest ---------------------------------------------------------------------------------------------

#[model(table = "postgresql_points")]
pub struct PostgresqlPoint {
    pub id: Id<PostgresqlPoint>,
    pub x: Option<Point>,
    #[column(default)]
    pub y: Option<Point>,
    #[column(default)]
    pub z: Option<Point>,
    pub array_of_points: Option<Vec<Point>>,
    pub legacy_x: Option<Point>,
    #[column(default)]
    pub legacy_y: Option<Point>,
    #[column(default)]
    pub legacy_z: Option<Point>,
}

/// `setup`: the points table (`default: [12.2, 13.3]` and `default: "(14.4,15.5)"` are both the point literal).
async fn points_table() -> Mig {
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table("postgresql_points", |t| {
            t.id();
            t.point("x").null();
            t.point("y").default_sql("'(12.2,13.3)'").null();
            t.point("z").default_sql("'(14.4,15.5)'").null();
            t.array("array_of_points", |e| {
                e.point();
            })
            .null();
            t.point("legacy_x").null();
            t.point("legacy_y").default_sql("'(12.2,13.3)'").null();
            t.point("legacy_z").default_sql("'(14.4,15.5)'").null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("setup: {e}"));
    m
}

/// A `:legacy_point` value as Rails records it: `[x, y]`.
fn legacy(p: Option<Point>) -> Value {
    p.map_or(Value::Null, |p| json!([p.x, p.y]))
}

/// `PostgresqlPoint.column_defaults[column]`: the column's default, cast to a point.
async fn column_default(db: &Db, column: &str) -> Option<Point> {
    let c = db
        .schema()
        .column("postgresql_points", column)
        .await
        .unwrap()
        .unwrap();
    match c.default {
        Some(
            loco_orm::reflect::DbDefault::Literal(s) | loco_orm::reflect::DbDefault::Expression(s),
        ) => s.split('\'').nth(1).unwrap_or(&s).parse::<Point>().ok(),
        None => None,
    }
}

/// `dump_table_schema(table)`.
async fn dump(m: &Mig, table: &str) -> String {
    m.db()
        .dump_schema(&loco_orm::migrate::DumpOptions::new().only(&[table]))
        .await
        .unwrap_or_else(|e| panic!("dump: {e}"))
        .render()
}

/// `test_column` / `test_legacy_column`: the column's type, SQL type, array flag and binary flag.
async fn point_column(m: &Mig, column: &str, lines: [&str; 4]) {
    let c = m
        .db()
        .schema()
        .column("postgresql_points", column)
        .await
        .unwrap()
        .unwrap();
    check(lines[0], &json!({"__sym": c.sql_type}));
    check(lines[1], &c.sql_type);
    check(lines[2], &!c.array);
    check(
        lines[3],
        &!matches!(c.ty, loco_orm::reflect::DbColumnType::Blob),
    );
}

#[tokio::test]
async fn adapters__postgresql__geometric__test_column() {
    if rails_skipped() {
        return;
    }
    let m = points_table().await;
    point_column(&m, "x", ["L40", "L41", "L42", "L45"]).await;
}

#[tokio::test]
async fn adapters__postgresql__geometric__test_default() {
    if rails_skipped() {
        return;
    }
    let m = points_table().await;
    let made = PostgresqlPoint::new().create(m.db()).await.unwrap();
    let made = PostgresqlPoint::find(made.id, m.db()).await.unwrap();
    check_held(
        "L49",
        &["assert_equal"],
        column_default(m.db(), "y").await == Some(Point::new(12.2, 13.3)),
    );
    check_held(
        "L50",
        &["assert_equal"],
        made.y == Some(Point::new(12.2, 13.3)),
    );
    check_held(
        "L52",
        &["assert_equal"],
        column_default(m.db(), "z").await == Some(Point::new(14.4, 15.5)),
    );
    check_held(
        "L53",
        &["assert_equal"],
        made.z == Some(Point::new(14.4, 15.5)),
    );
}

#[tokio::test]
async fn adapters__postgresql__geometric__test_schema_dumping() {
    if rails_skipped() {
        return;
    }
    let m = points_table().await;
    let out = dump(&m, "postgresql_points").await;
    check_match("L58", &out, r#"t\.point\("x"\)\.null\(\);"#);
    check_match(
        "L59",
        &out,
        r#"t\.point\("y"\)\.null\(\)\.default_sql\("'\(12\.2,13\.3\)'"\);"#,
    );
    check_match(
        "L60",
        &out,
        r#"t\.point\("z"\)\.null\(\)\.default_sql\("'\(14\.4,15\.5\)'"\);"#,
    );
}

#[tokio::test]
async fn adapters__postgresql__geometric__test_roundtrip() {
    if rails_skipped() {
        return;
    }
    let m = points_table().await;
    PostgresqlPoint::new()
        .x(Point::from([10.0, 25.2]))
        .create(m.db())
        .await
        .unwrap();
    let record = PostgresqlPoint::query()
        .first(m.db())
        .await
        .unwrap()
        .unwrap();
    check_held(
        "L66",
        &["assert_equal"],
        record.x == Some(Point::new(10.0, 25.2)),
    );
    let saved = record
        .change()
        .x(Point::new(1.1, 2.2))
        .update(m.db())
        .await
        .unwrap();
    let reloaded = PostgresqlPoint::find(saved.id, m.db()).await;
    check_held(
        "L70",
        &["assert"],
        reloaded.as_ref().is_ok_and(|r| r.id == saved.id),
    );
    let reloaded = reloaded.unwrap();
    check_held(
        "L71",
        &["assert_equal"],
        reloaded.x == Some(Point::new(1.1, 2.2)),
    );
}

#[tokio::test]
async fn adapters__postgresql__geometric__test_mutation() {
    if rails_skipped() {
        return;
    }
    let m = points_table().await;
    let mut moved = Point::new(10.0, 20.0);
    let p = PostgresqlPoint::new()
        .x(moved)
        .create(m.db())
        .await
        .unwrap();
    // `p.x.y = 25`: the loaded point's y coordinate, then `save!` and `reload`.
    moved.y = 25.0;
    let p = p.change().x(moved).update(m.db()).await.unwrap();
    let p = PostgresqlPoint::find(p.id, m.db()).await.unwrap();
    check_held(
        "L81",
        &["assert_equal"],
        p.x == Some(Point::new(10.0, 25.0)),
    );
    check("L82", &!p.clone().change().is_changed());
}

#[tokio::test]
async fn adapters__postgresql__geometric__test_array_assignment() {
    if rails_skipped() {
        return;
    }
    let m = points_table().await;
    let p = PostgresqlPoint::new()
        .x(Point::from([1.0, 2.0]))
        .create(m.db())
        .await
        .unwrap();
    check_held("L88", &["assert_equal"], p.x == Some(Point::new(1.0, 2.0)));
}

#[tokio::test]
async fn adapters__postgresql__geometric__test_hash_assignment() {
    if rails_skipped() {
        return;
    }
    // Rails assigns a Hash (`{x: 1, y: 2}`, `{"x" => 3, "y" => 4}`) to the point attribute and casts it. A typed
    // attribute has no Hash form: the port builds the `Point` from the same coordinates through its constructor
    // (`Point::new(x, y)`) and checks the attribute the record holds after it is written.
    let m = points_table().await;
    let p = PostgresqlPoint::new()
        .x(Point::new(1.0, 2.0))
        .y(Point::new(3.0, 4.0))
        .create(m.db())
        .await
        .unwrap();
    let p = PostgresqlPoint::find(p.id, m.db()).await.unwrap();
    check_held("L94", &["assert_equal"], p.x == Some(Point::new(1.0, 2.0)));
    check_held("L95", &["assert_equal"], p.y == Some(Point::new(3.0, 4.0)));
}

#[tokio::test]
async fn adapters__postgresql__geometric__test_string_assignment() {
    if rails_skipped() {
        return;
    }
    let m = points_table().await;
    let p = PostgresqlPoint::new()
        .x("(1, 2)".parse::<Point>().unwrap())
        .create(m.db())
        .await
        .unwrap();
    check_held("L101", &["assert_equal"], p.x == Some(Point::new(1.0, 2.0)));
}

#[tokio::test]
async fn adapters__postgresql__geometric__test_empty_string_assignment() {
    if rails_skipped() {
        return;
    }
    let _m = points_table().await;
    // `new(x: "")`: a blank string casts to nil.
    let x = parse_blank_as_none::<Point>("").unwrap();
    check("L106", &legacy(x));
}

#[tokio::test]
async fn adapters__postgresql__geometric__test_array_of_points_round_trip() {
    if rails_skipped() {
        return;
    }
    let m = points_table().await;
    let expected = vec![
        Point::new(1.0, 2.0),
        Point::new(2.0, 3.0),
        Point::new(3.0, 4.0),
    ];
    let p = PostgresqlPoint::new()
        .array_of_points(expected.clone())
        .create(m.db())
        .await
        .unwrap();
    check_held(
        "L117",
        &["assert_equal"],
        p.array_of_points.as_ref() == Some(&expected),
    );
    let p = PostgresqlPoint::find(p.id, m.db()).await.unwrap();
    check_held(
        "L120",
        &["assert_equal"],
        p.array_of_points.as_ref() == Some(&expected),
    );
}

#[tokio::test]
async fn adapters__postgresql__geometric__test_legacy_column() {
    if rails_skipped() {
        return;
    }
    let m = points_table().await;
    point_column(&m, "legacy_x", ["L125", "L126", "L127", "L130"]).await;
}

#[tokio::test]
async fn adapters__postgresql__geometric__test_legacy_default() {
    if rails_skipped() {
        return;
    }
    let m = points_table().await;
    let made = PostgresqlPoint::new().create(m.db()).await.unwrap();
    let made = PostgresqlPoint::find(made.id, m.db()).await.unwrap();
    check("L134", &legacy(column_default(m.db(), "legacy_y").await));
    check("L135", &legacy(made.legacy_y));
    check("L137", &legacy(column_default(m.db(), "legacy_z").await));
    check("L138", &legacy(made.legacy_z));
}

#[tokio::test]
async fn adapters__postgresql__geometric__test_legacy_schema_dumping() {
    if rails_skipped() {
        return;
    }
    let m = points_table().await;
    let out = dump(&m, "postgresql_points").await;
    check_match("L143", &out, r#"t\.point\("legacy_x"\)\.null\(\);"#);
    check_match(
        "L144",
        &out,
        r#"t\.point\("legacy_y"\)\.null\(\)\.default_sql\("'\(12\.2,13\.3\)'"\);"#,
    );
    check_match(
        "L145",
        &out,
        r#"t\.point\("legacy_z"\)\.null\(\)\.default_sql\("'\(14\.4,15\.5\)'"\);"#,
    );
}

#[tokio::test]
async fn adapters__postgresql__geometric__test_legacy_roundtrip() {
    if rails_skipped() {
        return;
    }
    let m = points_table().await;
    PostgresqlPoint::new()
        .legacy_x(Point::from([10.0, 25.2]))
        .create(m.db())
        .await
        .unwrap();
    let record = PostgresqlPoint::query()
        .first(m.db())
        .await
        .unwrap()
        .unwrap();
    check("L151", &legacy(record.legacy_x));
    let saved = record
        .change()
        .legacy_x(Point::from([1.1, 2.2]))
        .update(m.db())
        .await
        .unwrap();
    let reloaded = PostgresqlPoint::find(saved.id, m.db()).await;
    check_held(
        "L155",
        &["assert"],
        reloaded.as_ref().is_ok_and(|r| r.id == saved.id),
    );
    check("L156", &legacy(reloaded.unwrap().legacy_x));
}

#[tokio::test]
async fn adapters__postgresql__geometric__test_legacy_mutation() {
    if rails_skipped() {
        return;
    }
    let m = points_table().await;
    let mut moved = Point::from([10.0, 20.0]);
    let p = PostgresqlPoint::new()
        .legacy_x(moved)
        .create(m.db())
        .await
        .unwrap();
    // `p.legacy_x[1] = 25`: the second coordinate, then `save!` and `reload`.
    moved.y = 25.0;
    let p = p.change().legacy_x(moved).update(m.db()).await.unwrap();
    let p = PostgresqlPoint::find(p.id, m.db()).await.unwrap();
    check("L166", &legacy(p.legacy_x));
    check("L167", &!p.clone().change().is_changed());
}

// ---- PostgresqlGeometricTest -----------------------------------------------------------------------------------------

#[model(table = "postgresql_geometrics")]
pub struct PostgresqlGeometric {
    pub id: Id<PostgresqlGeometric>,
    pub a_line_segment: Option<LSeg>,
    pub a_box: Option<Box2D>,
    pub a_path: Option<Path>,
    pub a_polygon: Option<Polygon>,
    pub a_circle: Option<Circle>,
}

async fn geometrics_table() -> Mig {
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table("postgresql_geometrics", |t| {
            t.id();
            t.lseg("a_line_segment").null();
            t.box_("a_box").null();
            t.path("a_path").null();
            t.polygon("a_polygon").null();
            t.circle("a_circle").null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("setup: {e}"));
    m
}

/// The stored value's text, as PostgreSQL hands it to Rails.
async fn text_of(db: &Db, table: &str, column: &str, id: i64) -> String {
    raw::query::<(String,)>(&format!(
        "SELECT {column}::text FROM {table} WHERE id = {id}"
    ))
    .one(db)
    .await
    .unwrap()
    .0
}

/// `h = PostgresqlGeometric.find(g.id)`, then each attribute's text, checked at `lines`.
async fn check_geometric(db: &Db, g: &PostgresqlGeometric, lines: [&str; 5]) {
    let h = PostgresqlGeometric::find(g.id, db).await.unwrap();
    let id = *h.id.get();
    for (line, column) in
        lines
            .into_iter()
            .zip(["a_line_segment", "a_box", "a_path", "a_polygon", "a_circle"])
    {
        check(
            line,
            &text_of(db, "postgresql_geometrics", column, id).await,
        );
    }
}

#[tokio::test]
async fn adapters__postgresql__geometric__test_geometric_types() {
    if rails_skipped() {
        return;
    }
    let m = geometrics_table().await;
    let g = PostgresqlGeometric::new()
        .a_line_segment("(2.0, 3), (5.5, 7.0)".parse::<LSeg>().unwrap())
        .a_box("2.0, 3, 5.5, 7.0".parse::<Box2D>().unwrap())
        .a_path(
            "[(2.0, 3), (5.5, 7.0), (8.5, 11.0)]"
                .parse::<Path>()
                .unwrap(),
        )
        .a_polygon(
            "((2.0, 3), (5.5, 7.0), (8.5, 11.0))"
                .parse::<Polygon>()
                .unwrap(),
        )
        .a_circle("<(5.3, 10.4), 2>".parse::<Circle>().unwrap())
        .create(m.db())
        .await
        .unwrap();
    check_geometric(m.db(), &g, ["L204", "L205", "L206", "L207", "L208"]).await;
}

#[tokio::test]
async fn adapters__postgresql__geometric__test_alternative_format() {
    if rails_skipped() {
        return;
    }
    let m = geometrics_table().await;
    let g = PostgresqlGeometric::new()
        .a_line_segment("((2.0, 3), (5.5, 7.0))".parse::<LSeg>().unwrap())
        .a_box("(2.0, 3), (5.5, 7.0)".parse::<Box2D>().unwrap())
        .a_path(
            "((2.0, 3), (5.5, 7.0), (8.5, 11.0))"
                .parse::<Path>()
                .unwrap(),
        )
        .a_polygon("2.0, 3, 5.5, 7.0, 8.5, 11.0".parse::<Polygon>().unwrap())
        .a_circle("((5.3, 10.4), 2)".parse::<Circle>().unwrap())
        .create(m.db())
        .await
        .unwrap();
    check_geometric(m.db(), &g, ["L223", "L224", "L225", "L226", "L227"]).await;
}

#[tokio::test]
async fn adapters__postgresql__geometric__test_geometric_function() {
    if rails_skipped() {
        return;
    }
    let m = geometrics_table().await;
    // `[ ]` is an open path, `( )` a closed one.
    PostgresqlGeometric::new()
        .a_path(
            "[(2.0, 3), (5.5, 7.0), (8.5, 11.0)]"
                .parse::<Path>()
                .unwrap(),
        )
        .create(m.db())
        .await
        .unwrap();
    PostgresqlGeometric::new()
        .a_path(
            "((2.0, 3), (5.5, 7.0), (8.5, 11.0))"
                .parse::<Path>()
                .unwrap(),
        )
        .create(m.db())
        .await
        .unwrap();
    let open: Vec<bool> =
        raw::query::<(bool,)>("SELECT isopen(a_path) FROM postgresql_geometrics ORDER BY id ASC")
            .all(m.db())
            .await
            .unwrap()
            .into_iter()
            .map(|(b,)| b)
            .collect();
    check("L235", &json!(open));
    let closed: Vec<bool> =
        raw::query::<(bool,)>("SELECT isclosed(a_path) FROM postgresql_geometrics ORDER BY id ASC")
            .all(m.db())
            .await
            .unwrap()
            .into_iter()
            .map(|(b,)| b)
            .collect();
    check("L238", &json!(closed));
}

#[tokio::test]
async fn adapters__postgresql__geometric__test_schema_dumping_2() {
    if rails_skipped() {
        return;
    }
    let m = geometrics_table().await;
    let out = dump(&m, "postgresql_geometrics").await;
    check_match("L243", &out, r#"t\.lseg\("a_line_segment"\)\.null\(\);"#);
    check_match("L244", &out, r#"t\.box_\("a_box"\)\.null\(\);"#);
    check_match("L245", &out, r#"t\.path\("a_path"\)\.null\(\);"#);
    check_match("L246", &out, r#"t\.polygon\("a_polygon"\)\.null\(\);"#);
    check_match("L247", &out, r#"t\.circle\("a_circle"\)\.null\(\);"#);
}

// ---- PostgreSQLGeometricLineTest -------------------------------------------------------------------------------------

#[model(table = "postgresql_lines")]
pub struct PostgresqlLine {
    pub id: Id<PostgresqlLine>,
    pub a_line: Option<Line>,
}

async fn lines_table() -> Mig {
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table("postgresql_lines", |t| {
            t.id();
            t.line("a_line").null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("setup: {e}"));
    m
}

#[tokio::test]
async fn adapters__postgresql__geometric__test_geometric_line_type() {
    if rails_skipped() {
        return;
    }
    let m = lines_table().await;
    let g = PostgresqlLine::new()
        .a_line("{2.0, 3, 5.5}".parse::<Line>().unwrap())
        .create(m.db())
        .await
        .unwrap();
    let h = PostgresqlLine::find(g.id, m.db()).await.unwrap();
    check(
        "L279",
        &text_of(m.db(), "postgresql_lines", "a_line", *h.id.get()).await,
    );
}

#[tokio::test]
async fn adapters__postgresql__geometric__test_alternative_format_line_type() {
    if rails_skipped() {
        return;
    }
    let m = lines_table().await;
    let g = PostgresqlLine::new()
        .a_line("(2.0, 3), (4.0, 6.0)".parse::<Line>().unwrap())
        .create(m.db())
        .await
        .unwrap();
    let h = PostgresqlLine::find(g.id, m.db()).await.unwrap();
    check(
        "L289",
        &text_of(m.db(), "postgresql_lines", "a_line", *h.id.get()).await,
    );
}

#[tokio::test]
async fn adapters__postgresql__geometric__test_schema_dumping_for_line_type() {
    if rails_skipped() {
        return;
    }
    let m = lines_table().await;
    let out = dump(&m, "postgresql_lines").await;
    check_match("L294", &out, r#"t\.line\("a_line"\)\.null\(\);"#);
}

// ---- PostgreSQLGeometricTypesTest ------------------------------------------------------------------------------------

/// `create_table(:testings) { |t| t.<type> :<column> }`, then `assert_column_exists` (L372) and
/// `assert_type_correct` (L377).
async fn creating_column(column: &'static str) {
    let mut m = Mig::new().await;
    m.apply(move |s| {
        s.create_table("testings", |t| {
            t.id();
            match column {
                "foo_point" => t.point(column),
                "foo_line" => t.line(column),
                "foo_lseg" => t.lseg(column),
                "foo_box" => t.box_(column),
                "foo_path" => t.path(column),
                "foo_polygon" => t.polygon(column),
                "foo_circle" => t.circle(column),
                other => panic!("no geometric column {other}"),
            }
            .null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("setup: {e}"));
    let col = m.db().schema().column("testings", column).await.unwrap();
    check("L372", &col.is_some());
    let col = col.unwrap();
    check("L377", &json!({"__sym": col.sql_type}));
}

#[tokio::test]
async fn adapters__postgresql__geometric__test_creating_column_with_point_type() {
    if rails_skipped() {
        return;
    }
    creating_column("foo_point").await;
}

#[tokio::test]
async fn adapters__postgresql__geometric__test_creating_column_with_line_type() {
    if rails_skipped() {
        return;
    }
    creating_column("foo_line").await;
}

#[tokio::test]
async fn adapters__postgresql__geometric__test_creating_column_with_lseg_type() {
    if rails_skipped() {
        return;
    }
    creating_column("foo_lseg").await;
}

#[tokio::test]
async fn adapters__postgresql__geometric__test_creating_column_with_box_type() {
    if rails_skipped() {
        return;
    }
    creating_column("foo_box").await;
}

#[tokio::test]
async fn adapters__postgresql__geometric__test_creating_column_with_path_type() {
    if rails_skipped() {
        return;
    }
    creating_column("foo_path").await;
}

#[tokio::test]
async fn adapters__postgresql__geometric__test_creating_column_with_polygon_type() {
    if rails_skipped() {
        return;
    }
    creating_column("foo_polygon").await;
}

#[tokio::test]
async fn adapters__postgresql__geometric__test_creating_column_with_circle_type() {
    if rails_skipped() {
        return;
    }
    creating_column("foo_circle").await;
}
