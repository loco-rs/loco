//! `adapters/postgresql/geometric_test.rb`: the `point` column (and its legacy array reading), `lseg` / `box` /
//! `path` / `polygon` / `circle`, `line`, and the `create_table` column kinds. PostgreSQL only.
use loco_orm::pg::PathOps;
use loco_orm::pg::{Box2D, Circle, LSeg, Line, Path, Point, Polygon};
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::reflect::DbColumn;
use loco_orm_conformance::mig::{Mig, Sym};
use loco_orm_conformance::oracle::{check_held, check_match, rails_skipped};
use loco_orm_conformance::prelude::*;
use serde_json::json;

async fn run(cx: &Cx, sql: &str) {
    raw::execute(sql)
        .run()
        .on(cx.db())
        .await
        .unwrap_or_else(|e| panic!("{sql}: {e}"));
}

/// `dump_table_schema table`.
async fn dump_table(cx: &Cx, table: &str) -> String {
    cx.db()
        .dump_schema(&loco_orm::migrate::DumpOptions::new().only(&[table]))
        .await
        .unwrap_or_else(|e| panic!("dump: {e}"))
        .render()
}

/// The column's kind as the symbol Rails' `column.type` is.
fn kind_of(column: &DbColumn) -> Sym {
    use loco_orm::migrate::reflect::PgKind;
    Sym::new(match column.pg_kind() {
        Some(PgKind::Point) => "point",
        Some(PgKind::Line) => "line",
        Some(PgKind::LSeg) => "lseg",
        Some(PgKind::Box) => "box",
        Some(PgKind::Path) => "path",
        Some(PgKind::Polygon) => "polygon",
        Some(PgKind::Circle) => "circle",
        _ => "other",
    })
}

// ----- PostgresqlPointTest ----------------------------------------------------------------

#[model(table_name = "postgresql_points")]
pub struct PgPoint {
    pub id: Id<PgPoint>,
    pub x: Option<Point>,
    pub y: Option<Point>,
    pub z: Option<Point>,
    pub array_of_points: Option<Vec<Point>>,
    pub legacy_x: Option<Point>,
    pub legacy_y: Option<Point>,
    pub legacy_z: Option<Point>,
}

/// The test's `setup`: the table with its point columns and defaults.
async fn points() -> Cx {
    let cx = Cx::isolated(&[]).await;
    run(
        &cx,
        "CREATE TABLE postgresql_points (id bigserial PRIMARY KEY, x point, y point DEFAULT '(12.2,13.3)', \
         z point DEFAULT '(14.4,15.5)', array_of_points point[], legacy_x point, \
         legacy_y point DEFAULT '(12.2,13.3)', legacy_z point DEFAULT '(14.4,15.5)')",
    )
    .await;
    cx
}

/// `PostgresqlPoint.column_defaults[name]`: the column's default in the catalog, as a point.
async fn column_default(cx: &Cx, name: &str) -> Option<Point> {
    let column = cx
        .db()
        .schema()
        .column("postgresql_points", name)
        .await
        .unwrap()
        .unwrap();
    column.default_text().map(|text| text.parse().unwrap())
}

/// `ActiveRecord::Point`, as the trace holds the struct.
fn point(point: Option<Point>) -> serde_json::Value {
    point.map_or(
        serde_json::Value::Null,
        |p| json!({ "__struct": "ActiveRecord::Point", "members": { "x": p.x, "y": p.y } }),
    )
}

/// An array of points.
fn points_of(points: Option<&[Point]>) -> Vec<serde_json::Value> {
    let points = points.unwrap_or_default();
    points.iter().map(|p| point(Some(*p))).collect()
}

fn pair(point: Option<Point>) -> Vec<f64> {
    point.map_or_else(Vec::new, |p| vec![p.x, p.y])
}

#[tokio::test]
async fn adapters__postgresql__geometric__test_column() {
    if rails_skipped() {
        return;
    }
    let cx = points().await;
    let column = cx
        .db()
        .schema()
        .column("postgresql_points", "x")
        .await
        .unwrap()
        .unwrap();
    check("L40", &kind_of(&column));
    check("L41", &column.sql_type);
    check_held("L42", &["refute_predicate"], !column.array);
    check_held("L45", &["refute_predicate"], column.sql_type != "bytea");
}

#[tokio::test]
async fn adapters__postgresql__geometric__test_default() {
    if rails_skipped() {
        return;
    }
    let cx = points().await;
    // `column_defaults` is what the catalog says; `PostgresqlPoint.new` is what a new row takes.
    let row = PgPoint::new().create().on(cx.db()).await.unwrap();
    check("L49", &point(column_default(&cx, "y").await));
    check("L50", &point(row.y));
    check("L52", &point(column_default(&cx, "z").await));
    check("L53", &point(row.z));
}

#[tokio::test]
async fn adapters__postgresql__geometric__test_schema_dumping() {
    if rails_skipped() {
        return;
    }
    let cx = points().await;
    let out = dump_table(&cx, "postgresql_points").await;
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
    let cx = points().await;
    let db = cx.db();
    PgPoint::new()
        .set(
            PgPoint::x,
            Point::cast(&json!([10, 25.2])).unwrap().unwrap(),
        )
        .create()
        .on(db)
        .await
        .unwrap();
    let record = PgPoint::query().sole().on(db).await.unwrap();
    check("L66", &point(record.x));
    let saved = record
        .change()
        .set(PgPoint::x, Point::new(1.1, 2.2))
        .update()
        .on(db)
        .await;
    check_held("L70", &["assert"], saved.is_ok());
    let again = PgPoint::find(saved.unwrap().id).on(db).await.unwrap();
    check("L71", &point(again.x));
}

#[tokio::test]
async fn adapters__postgresql__geometric__test_mutation() {
    if rails_skipped() {
        return;
    }
    let cx = points().await;
    let db = cx.db();
    let p = PgPoint::new()
        .set(PgPoint::x, Point::new(10.0, 20.0))
        .create()
        .on(db)
        .await
        .unwrap();
    // `p.x.y = 25; p.save!; p.reload`
    let moved = Point {
        y: 25.0,
        ..p.x.unwrap_or_default()
    };
    let p = p
        .change()
        .set(PgPoint::x, moved)
        .update()
        .on(db)
        .await
        .unwrap();
    let p = PgPoint::find(p.id).on(db).await.unwrap();
    check("L81", &point(p.x));
    check_held(
        "L82",
        &["refute_predicate"],
        !p.change().has_changes_to_save(),
    );
}

#[tokio::test]
async fn adapters__postgresql__geometric__test_array_assignment() {
    if rails_skipped() {
        return;
    }
    let _cx = points().await;
    let p = PgPoint::new().set(PgPoint::x, Point::cast(&json!([1, 2])).unwrap());
    check("L88", &point(p.attribute(PgPoint::x)));
}

#[tokio::test]
async fn adapters__postgresql__geometric__test_hash_assignment() {
    if rails_skipped() {
        return;
    }
    let _cx = points().await;
    let p = PgPoint::new()
        .set(PgPoint::x, Point::cast(&json!({"x": 1, "y": 2})).unwrap())
        .set(PgPoint::y, Point::cast(&json!({"x": 3, "y": 4})).unwrap());
    check("L94", &point(p.attribute(PgPoint::x)));
    check("L95", &point(p.attribute(PgPoint::y)));
}

#[tokio::test]
async fn adapters__postgresql__geometric__test_string_assignment() {
    if rails_skipped() {
        return;
    }
    let _cx = points().await;
    let p = PgPoint::new().set(PgPoint::x, Point::cast(&json!("(1, 2)")).unwrap());
    check("L101", &point(p.attribute(PgPoint::x)));
}

#[tokio::test]
async fn adapters__postgresql__geometric__test_empty_string_assignment() {
    if rails_skipped() {
        return;
    }
    let _cx = points().await;
    let p = PgPoint::new().set(PgPoint::x, Point::cast(&json!("")).unwrap());
    check("L106", &point(p.attribute(PgPoint::x)));
}

#[tokio::test]
async fn adapters__postgresql__geometric__test_array_of_points_round_trip() {
    if rails_skipped() {
        return;
    }
    let cx = points().await;
    let db = cx.db();
    let expected = vec![
        Point::new(1.0, 2.0),
        Point::new(2.0, 3.0),
        Point::new(3.0, 4.0),
    ];
    let p = PgPoint::new().set(PgPoint::array_of_points, expected);
    let assigned = p.attribute(PgPoint::array_of_points);
    check("L117", &points_of(assigned.as_deref()));
    let p = p.create().on(db).await.unwrap();
    let p = PgPoint::find(p.id).on(db).await.unwrap();
    check("L120", &points_of(p.array_of_points.as_deref()));
}

#[tokio::test]
async fn adapters__postgresql__geometric__test_legacy_column() {
    if rails_skipped() {
        return;
    }
    let cx = points().await;
    let column = cx
        .db()
        .schema()
        .column("postgresql_points", "legacy_x")
        .await
        .unwrap()
        .unwrap();
    check("L125", &kind_of(&column));
    check("L126", &column.sql_type);
    check_held("L127", &["refute_predicate"], !column.array);
    check_held("L130", &["refute_predicate"], column.sql_type != "bytea");
}

#[tokio::test]
async fn adapters__postgresql__geometric__test_legacy_default() {
    if rails_skipped() {
        return;
    }
    let cx = points().await;
    let row = PgPoint::new().create().on(cx.db()).await.unwrap();
    // The legacy type reads a point as `[x, y]`.
    check("L134", &pair(column_default(&cx, "legacy_y").await));
    check("L135", &pair(row.legacy_y));
    check("L137", &pair(column_default(&cx, "legacy_z").await));
    check("L138", &pair(row.legacy_z));
}

#[tokio::test]
async fn adapters__postgresql__geometric__test_legacy_schema_dumping() {
    if rails_skipped() {
        return;
    }
    let cx = points().await;
    let out = dump_table(&cx, "postgresql_points").await;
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
    let cx = points().await;
    let db = cx.db();
    PgPoint::new()
        .set(
            PgPoint::legacy_x,
            Point::cast(&json!([10, 25.2])).unwrap().unwrap(),
        )
        .create()
        .on(db)
        .await
        .unwrap();
    let record = PgPoint::query().sole().on(db).await.unwrap();
    check("L151", &pair(record.legacy_x));
    let saved = record
        .change()
        .set(
            PgPoint::legacy_x,
            Point::cast(&json!([1.1, 2.2])).unwrap().unwrap(),
        )
        .update()
        .on(db)
        .await;
    check_held("L155", &["assert"], saved.is_ok());
    let again = PgPoint::find(saved.unwrap().id).on(db).await.unwrap();
    check("L156", &pair(again.legacy_x));
}

#[tokio::test]
async fn adapters__postgresql__geometric__test_legacy_mutation() {
    if rails_skipped() {
        return;
    }
    let cx = points().await;
    let db = cx.db();
    let p = PgPoint::new()
        .set(PgPoint::legacy_x, Point::new(10.0, 20.0))
        .create()
        .on(db)
        .await
        .unwrap();
    // `p.legacy_x[1] = 25; p.save!; p.reload`
    let moved = Point {
        y: 25.0,
        ..p.legacy_x.unwrap_or_default()
    };
    let p = p
        .change()
        .set(PgPoint::legacy_x, moved)
        .update()
        .on(db)
        .await
        .unwrap();
    let p = PgPoint::find(p.id).on(db).await.unwrap();
    check("L166", &pair(p.legacy_x));
    check_held(
        "L167",
        &["refute_predicate"],
        !p.change().has_changes_to_save(),
    );
}

// ----- PostgresqlGeometricTest -----------------------------------------------------------------

#[model(table_name = "postgresql_geometrics")]
pub struct PgGeometric {
    pub id: Id<PgGeometric>,
    pub a_line_segment: Option<LSeg>,
    pub a_box: Option<Box2D>,
    pub a_path: Option<Path>,
    pub a_polygon: Option<Polygon>,
    pub a_circle: Option<Circle>,
}

async fn geometrics() -> Cx {
    let cx = Cx::isolated(&[]).await;
    run(
        &cx,
        "CREATE TABLE postgresql_geometrics (id bigserial PRIMARY KEY, a_line_segment lseg, a_box box, \
         a_path path, a_polygon polygon, a_circle circle)",
    )
    .await;
    cx
}

/// Assign the five geometric values from their text forms, save, and read the row back.
async fn geometric_row(
    cx: &Cx,
    segment: &str,
    boxed: &str,
    path: &str,
    polygon: &str,
    circle: &str,
) -> PgGeometric {
    let db = cx.db();
    let g = PgGeometric::new()
        .set(
            PgGeometric::a_line_segment,
            segment.parse::<LSeg>().unwrap(),
        )
        .set(PgGeometric::a_box, boxed.parse::<Box2D>().unwrap())
        .set(PgGeometric::a_path, path.parse::<Path>().unwrap())
        .set(PgGeometric::a_polygon, polygon.parse::<Polygon>().unwrap())
        .set(PgGeometric::a_circle, circle.parse::<Circle>().unwrap())
        .create()
        .on(db)
        .await
        .unwrap();
    PgGeometric::find(g.id).on(db).await.unwrap()
}

#[allow(
    clippy::ref_option,
    reason = "the helper is called with `&row.column` at every call site; `Option<&T>` would need `.as_ref()` at each"
)]
fn shown<T: std::fmt::Display>(value: &Option<T>) -> Option<String> {
    value.as_ref().map(ToString::to_string)
}

#[tokio::test]
async fn adapters__postgresql__geometric__test_geometric_types() {
    if rails_skipped() {
        return;
    }
    let cx = geometrics().await;
    let h = geometric_row(
        &cx,
        "(2.0, 3), (5.5, 7.0)",
        "2.0, 3, 5.5, 7.0",
        "[(2.0, 3), (5.5, 7.0), (8.5, 11.0)]",
        "((2.0, 3), (5.5, 7.0), (8.5, 11.0))",
        "<(5.3, 10.4), 2>",
    )
    .await;
    check("L204", &shown(&h.a_line_segment));
    // reordered to store the upper right corner then the bottom left one
    check("L205", &shown(&h.a_box));
    check("L206", &shown(&h.a_path));
    check("L207", &shown(&h.a_polygon));
    check("L208", &shown(&h.a_circle));
}

#[tokio::test]
async fn adapters__postgresql__geometric__test_alternative_format() {
    if rails_skipped() {
        return;
    }
    let cx = geometrics().await;
    let h = geometric_row(
        &cx,
        "((2.0, 3), (5.5, 7.0))",
        "(2.0, 3), (5.5, 7.0)",
        "((2.0, 3), (5.5, 7.0), (8.5, 11.0))",
        "2.0, 3, 5.5, 7.0, 8.5, 11.0",
        "((5.3, 10.4), 2)",
    )
    .await;
    check("L223", &shown(&h.a_line_segment));
    check("L224", &shown(&h.a_box));
    check("L225", &shown(&h.a_path));
    check("L226", &shown(&h.a_polygon));
    check("L227", &shown(&h.a_circle));
}

#[tokio::test]
async fn adapters__postgresql__geometric__test_geometric_function() {
    if rails_skipped() {
        return;
    }
    let cx = geometrics().await;
    let db = cx.db();
    // `[ ]` is an open path, `( )` a closed one.
    for text in [
        "[(2.0, 3), (5.5, 7.0), (8.5, 11.0)]",
        "((2.0, 3), (5.5, 7.0), (8.5, 11.0))",
    ] {
        PgGeometric::new()
            .set(PgGeometric::a_path, text.parse::<Path>().unwrap())
            .create()
            .on(db)
            .await
            .unwrap();
    }
    // `SELECT isopen(a_path) ... ORDER BY id`, then `isclosed`: each row's answer from the function over the row.
    let all = PgGeometric::query()
        .order(PgGeometric::id)
        .all()
        .on(db)
        .await
        .unwrap();
    let open_ids: Vec<i64> = PgGeometric::filter(PgGeometric::a_path.is_open())
        .all()
        .on(db)
        .await
        .unwrap()
        .iter()
        .map(|r| *r.id.get())
        .collect();
    let closed_ids: Vec<i64> = PgGeometric::filter(PgGeometric::a_path.is_closed())
        .all()
        .on(db)
        .await
        .unwrap()
        .iter()
        .map(|r| *r.id.get())
        .collect();
    let open: Vec<bool> = all.iter().map(|r| open_ids.contains(r.id.get())).collect();
    let closed: Vec<bool> = all
        .iter()
        .map(|r| closed_ids.contains(r.id.get()))
        .collect();
    check("L235", &open);
    check("L238", &closed);
}

#[tokio::test]
async fn adapters__postgresql__geometric__test_schema_dumping_2() {
    if rails_skipped() {
        return;
    }
    let cx = geometrics().await;
    let out = dump_table(&cx, "postgresql_geometrics").await;
    check_match("L243", &out, r#"t\.lseg\("a_line_segment"\)\.null\(\);"#);
    check_match("L244", &out, r#"t\.box_\("a_box"\)\.null\(\);"#);
    check_match("L245", &out, r#"t\.path\("a_path"\)\.null\(\);"#);
    check_match("L246", &out, r#"t\.polygon\("a_polygon"\)\.null\(\);"#);
    check_match("L247", &out, r#"t\.circle\("a_circle"\)\.null\(\);"#);
}

// ----- PostgreSQLGeometricLineTest ---------------------------------------------------------------

#[model(table_name = "postgresql_lines")]
pub struct PgLine {
    pub id: Id<PgLine>,
    pub a_line: Option<Line>,
}

async fn lines() -> Cx {
    let cx = Cx::isolated(&[]).await;
    run(
        &cx,
        "CREATE TABLE postgresql_lines (id bigserial PRIMARY KEY, a_line line)",
    )
    .await;
    cx
}

#[tokio::test]
async fn adapters__postgresql__geometric__test_geometric_line_type() {
    if rails_skipped() {
        return;
    }
    let cx = lines().await;
    let g = PgLine::new()
        .set(PgLine::a_line, "{2.0, 3, 5.5}".parse::<Line>().unwrap())
        .create()
        .on(cx.db())
        .await
        .unwrap();
    let h = PgLine::find(g.id).on(cx.db()).await.unwrap();
    check("L279", &shown(&h.a_line));
}

#[tokio::test]
async fn adapters__postgresql__geometric__test_alternative_format_line_type() {
    if rails_skipped() {
        return;
    }
    let cx = lines().await;
    let g = PgLine::new()
        .set(
            PgLine::a_line,
            "(2.0, 3), (4.0, 6.0)".parse::<Line>().unwrap(),
        )
        .create()
        .on(cx.db())
        .await
        .unwrap();
    let h = PgLine::find(g.id).on(cx.db()).await.unwrap();
    check("L289", &shown(&h.a_line));
}

#[tokio::test]
async fn adapters__postgresql__geometric__test_schema_dumping_for_line_type() {
    if rails_skipped() {
        return;
    }
    let cx = lines().await;
    let out = dump_table(&cx, "postgresql_lines").await;
    check_match("L294", &out, r#"t\.line\("a_line"\)\.null\(\);"#);
}

// ----- PostgreSQLGeometricTypesTest ---------------------------------------------------------------

/// `connection.create_table(:testings) { |t| t.<kind> :foo_<kind> }`, then `column_exists?` and the column's type.
async fn creating_column(kind: &'static str) {
    let mut m = Mig::new().await;
    let name = format!("foo_{kind}");
    let column = name.clone();
    m.apply(move |s| {
        s.create_table("testings", |t| {
            match kind {
                "point" => t.point(&column),
                "line" => t.line(&column),
                "lseg" => t.lseg(&column),
                "box" => t.box_(&column),
                "path" => t.path(&column),
                "polygon" => t.polygon(&column),
                "circle" => t.circle(&column),
                _ => unreachable!("{kind}"),
            };
        });
    })
    .await
    .unwrap();
    let column = m.db().schema().column("testings", &name).await.unwrap();
    check_held("L372", &["assert"], column.is_some());
    check("L377", &kind_of(&column.unwrap()));
}

macro_rules! creating_column_test {
    ($name:ident, $kind:literal) => {
        #[tokio::test]
        async fn $name() {
            if rails_skipped() {
                return;
            }
            creating_column($kind).await;
        }
    };
}

creating_column_test!(
    adapters__postgresql__geometric__test_creating_column_with_point_type,
    "point"
);
creating_column_test!(
    adapters__postgresql__geometric__test_creating_column_with_line_type,
    "line"
);
creating_column_test!(
    adapters__postgresql__geometric__test_creating_column_with_lseg_type,
    "lseg"
);
creating_column_test!(
    adapters__postgresql__geometric__test_creating_column_with_box_type,
    "box"
);
creating_column_test!(
    adapters__postgresql__geometric__test_creating_column_with_path_type,
    "path"
);
creating_column_test!(
    adapters__postgresql__geometric__test_creating_column_with_polygon_type,
    "polygon"
);
creating_column_test!(
    adapters__postgresql__geometric__test_creating_column_with_circle_type,
    "circle"
);
