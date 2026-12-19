//! Functions and operators of the `lseg`/`path`/`polygon`/`circle`/`line` family (D1609).
//! PostgreSQL only; SQLite reports `Unsupported`.

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::pg::{Box2D, Circle, LSeg, Line, Path, Point, Polygon};
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::Dialect;

#[model(table_name = "d1609_shapes")]
pub struct Shape {
    pub id: Id<Shape>,
    pub name: String,
    pub seg: Option<LSeg>,
    pub trail: Option<Path>,
    pub area_poly: Option<Polygon>,
    pub disc: Option<Circle>,
    pub fence: Option<Box2D>,
    pub axis: Option<Line>,
}

const fn p(x: f64, y: f64) -> Point {
    Point::new(x, y)
}

#[test]
fn sql_snapshots() -> Result<()> {
    let cases: [(&str, Query<Shape>, &str); 6] = [
        (
            "area",
            Shape::query().filter(Shape::disc.area().gt(1.0f64)),
            r#"area("d1609_shapes"."disc")"#,
        ),
        (
            "length",
            Shape::query().filter(Shape::seg.shape_length().gt(1.0f64)),
            r#"length("d1609_shapes"."seg")"#,
        ),
        (
            "npoints",
            Shape::query().filter(Shape::area_poly.npoints().gt(3i32)),
            r#"npoints("d1609_shapes"."area_poly")"#,
        ),
        (
            "radius",
            Shape::query().filter(Shape::disc.radius().gt(1.0f64)),
            r#"radius("d1609_shapes"."disc")"#,
        ),
        (
            "intersects",
            Shape::query().filter(Shape::seg.intersects(LSeg {
                start: p(0.0, 0.0),
                end: p(1.0, 1.0),
            })),
            r#""d1609_shapes"."seg" ?# "#,
        ),
        (
            "parallel",
            Shape::query().filter(Shape::axis.parallel(Line {
                a: 1.0,
                b: 0.0,
                c: 0.0,
            })),
            r#""d1609_shapes"."axis" ?|| "#,
        ),
    ];
    for (name, q, want) in cases {
        let pg = q.clone().select(Shape::id).to_sql(Dialect::Postgres)?;
        assert!(pg.contains(want), "{name}: {pg}");
        assert!(
            q.select(Shape::id).to_sql(Dialect::Sqlite).is_err(),
            "{name}: sqlite must refuse"
        );
    }
    Ok(())
}

#[tokio::test]
async fn geometry_ops() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("d1609_geometry_ops: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    raw::execute("DROP TABLE IF EXISTS d1609_shapes")
        .run()
        .on(&db)
        .await?;
    raw::execute(
        "CREATE TABLE d1609_shapes (id bigserial PRIMARY KEY, name text NOT NULL, seg lseg, \
         trail path, area_poly polygon, disc circle, fence box, axis line)",
    )
    .run()
    .on(&db)
    .await?;
    Shape::new()
        .set(Shape::name, "a")
        .set(
            Shape::seg,
            LSeg {
                start: p(0.0, 0.0),
                end: p(3.0, 4.0),
            },
        )
        .set(
            Shape::trail,
            Path {
                closed: false,
                points: vec![p(0.0, 0.0), p(3.0, 4.0), p(3.0, 0.0)],
            },
        )
        .set(
            Shape::area_poly,
            Polygon {
                points: vec![p(0.0, 0.0), p(4.0, 0.0), p(4.0, 3.0), p(0.0, 3.0)],
            },
        )
        .set(
            Shape::disc,
            Circle {
                center: p(1.0, 1.0),
                radius: 2.0,
            },
        )
        .set(
            Shape::fence,
            Box2D {
                upper_right: p(4.0, 3.0),
                lower_left: p(0.0, 0.0),
            },
        )
        .set(
            Shape::axis,
            Line {
                a: 1.0,
                b: 0.0,
                c: -2.0,
            },
        )
        .create()
        .on(&db)
        .await?;
    let one = Shape::query();

    let r: (Option<f64>,) = one
        .clone()
        .select((Shape::seg.shape_length(),))
        .one()
        .on(&db)
        .await?;
    assert_eq!(r.0, Some(5.0));
    let r: (Option<f64>,) = one
        .clone()
        .select((Shape::trail.shape_length(),))
        .one()
        .on(&db)
        .await?;
    assert_eq!(r.0, Some(9.0));
    let r: (Option<i32>,) = one
        .clone()
        .select((Shape::trail.npoints(),))
        .one()
        .on(&db)
        .await?;
    assert_eq!(r.0, Some(3));
    let r: (Option<i32>,) = one
        .clone()
        .select((Shape::area_poly.npoints(),))
        .one()
        .on(&db)
        .await?;
    assert_eq!(r.0, Some(4));
    let r: (Option<f64>,) = one
        .clone()
        .select((Shape::fence.area(),))
        .one()
        .on(&db)
        .await?;
    assert_eq!(r.0, Some(12.0));
    let r: (Option<f64>,) = one
        .clone()
        .select((Shape::disc.radius(),))
        .one()
        .on(&db)
        .await?;
    assert_eq!(r.0, Some(2.0));
    let r: (Option<f64>,) = one
        .clone()
        .select((Shape::disc.diameter(),))
        .one()
        .on(&db)
        .await?;
    assert_eq!(r.0, Some(4.0));
    let r: (Option<f64>,) = one
        .clone()
        .select((Shape::fence.width(),))
        .one()
        .on(&db)
        .await?;
    assert_eq!(r.0, Some(4.0));
    let r: (Option<f64>,) = one
        .clone()
        .select((Shape::fence.height(),))
        .one()
        .on(&db)
        .await?;
    assert_eq!(r.0, Some(3.0));
    let r: (Option<Point>,) = one
        .clone()
        .select((Shape::disc.center(),))
        .one()
        .on(&db)
        .await?;
    assert_eq!(r.0, Some(p(1.0, 1.0)));
    let r: (Option<Point>,) = one
        .clone()
        .select((Shape::fence.center(),))
        .one()
        .on(&db)
        .await?;
    assert_eq!(r.0, Some(p(2.0, 1.5)));
    let r: (Option<Circle>,) = one
        .clone()
        .select((Shape::disc.translated_by(p(1.0, 2.0)),))
        .one()
        .on(&db)
        .await?;
    assert_eq!(
        r.0,
        Some(Circle {
            center: p(2.0, 3.0),
            radius: 2.0
        })
    );

    // As predicates.
    let n = Shape::query()
        .filter(Shape::trail.is_open())
        .filter(Shape::seg.intersects(LSeg {
            start: p(0.0, 4.0),
            end: p(3.0, 0.0),
        }))
        .filter(Shape::axis.parallel(Line {
            a: 3.0,
            b: 0.0,
            c: 1.0,
        }))
        .filter(Shape::axis.perpendicular(Line {
            a: 0.0,
            b: 1.0,
            c: 0.0,
        }))
        .filter(Shape::fence.strictly_left_of(Box2D {
            upper_right: p(9.0, 3.0),
            lower_left: p(5.0, 0.0),
        }))
        .filter(Shape::fence.same_as(Box2D {
            upper_right: p(4.0, 3.0),
            lower_left: p(0.0, 0.0),
        }))
        .filter(Shape::disc.area().gt(12.0f64))
        .count()
        .on(&db)
        .await?;
    assert_eq!(n, 1);
    let none = Shape::query()
        .filter(Shape::trail.is_closed())
        .count()
        .on(&db)
        .await?;
    assert_eq!(none, 0);
    Ok(())
}
