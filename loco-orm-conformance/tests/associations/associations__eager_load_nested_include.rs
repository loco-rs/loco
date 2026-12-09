//! `associations/eager_load_nested_include_test.rb` (unit HY, D242): the missing-data row is ported; the polymorphic include row is a gap.

use loco_orm_conformance::oracle::Dialect as OracleDialect;
use loco_orm_conformance::prelude::*;

/// A gap on both dialects.
fn gap(slug: &str) -> bool {
    known_gap(OracleDialect::Sqlite, slug) || known_gap(OracleDialect::Postgres, slug)
}

#[tokio::test]
async fn associations__eager_load_nested_include__test_include_query() {
    use loco_orm_conformance::ar::assoc::ag::{
        AgCircle, AgNonPolyOne, AgNonPolyTwo, AgPaint, AgPaintColor, AgPaintLoaded, AgPaintTexture,
        AgShape, AgShapeExpression, AgSquare, AgTriangle,
    };
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    // `generate_test_object_graphs`: 50 of each simple shape / non-poly row, 50 paints pointing at
    // a non-poly row, then 100 shape expressions over a (here cycled) shape and paint.
    let (mut circles, mut squares, mut triangles) = (vec![], vec![], vec![]);
    let (mut ones, mut twos) = (vec![], vec![]);
    for _ in 0..50 {
        circles.push(AgCircle::new().create(&tx).await.unwrap().id);
        squares.push(AgSquare::new().create(&tx).await.unwrap().id);
        triangles.push(AgTriangle::new().create(&tx).await.unwrap().id);
        ones.push(AgNonPolyOne::new().create(&tx).await.unwrap().id);
        twos.push(AgNonPolyTwo::new().create(&tx).await.unwrap().id);
    }
    let (mut colors, mut textures) = (vec![], vec![]);
    for i in 0..50 {
        colors.push(AgPaintColor::new().non_poly_one_id(ones[(i * 7) % 50]).create(&tx).await.unwrap().id);
        textures.push(AgPaintTexture::new().non_poly_two_id(twos[(i * 11) % 50]).create(&tx).await.unwrap().id);
    }
    for i in 0..100usize {
        let shape = match i % 3 {
            0 => AgShape::AgCircle(circles[i % 50]),
            1 => AgShape::AgSquare(squares[i % 50]),
            _ => AgShape::AgTriangle(triangles[i % 50]),
        };
        let paint = if i % 2 == 0 {
            AgPaint::AgPaintColor(colors[(i * 3) % 50])
        } else {
            AgPaint::AgPaintTexture(textures[(i * 3) % 50])
        };
        AgShapeExpression::new().shape(shape).paint(paint).create(&tx).await.unwrap();
    }
    // `ShapeExpression.all.merge!(includes: [:shape, { paint: :non_poly }]).to_a`
    let res = AgShapeExpression::query()
        .with(AgShapeExpression::shape)
        .with(
            AgShapeExpression::paint
                .on_ag_paint_color(AgPaintColor::non_poly)
                .on_ag_paint_texture(AgPaintTexture::non_poly),
        )
        .all(&tx)
        .await
        .unwrap();
    check("L95", &res.len());
    let (all_loaded, sql) = capture(async {
        res.iter().all(|se| {
            se.shape().is_some()
                && match se.paint().unwrap() {
                    AgPaintLoaded::AgPaintColor(c) => c.non_poly().is_some(),
                    AgPaintLoaded::AgPaintTexture(t) => t.non_poly().is_some(),
                }
        })
    })
    .await;
    check("L96", &sql.statements.len());
    all_loaded.then_some(()).expect("every shape and paint.non_poly is loaded");
}

#[tokio::test]
async fn associations__eager_load_nested_include__test_missing_data_in_a_nested_include_should_not_cause_errors_when_constructing_objects(
) {
    use loco_orm_conformance::ar::assoc::hy::{
        NiAuthor, NiAuthorFavorite, NiCategorization, NiCategory, NiComment, NiPost,
    };
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    // `Author.create!(name: "Davey McDave")`, a post, a comment, and a categorization of the
    // post by the author under the first category; the author has no `author_favorites`.
    let author = NiAuthor::new().name("Davey McDave").create(&tx).await.unwrap();
    let post = NiPost::new()
        .author_id(author.id)
        .title("Davey Speaks")
        .body("Expressive wordage")
        .create(&tx)
        .await
        .unwrap();
    NiComment::new()
        .post_id(post.id)
        .body("Inflammatory doublespeak")
        .create(&tx)
        .await
        .unwrap();
    let category = NiCategory::query().order_by(NiCategory::id).first(&tx).await.unwrap();
    NiCategorization::new()
        .post_id(post.id)
        .author_id(author.id)
        .category_id(category.map(|c| c.id))
        .create(&tx)
        .await
        .unwrap();
    let authors = NiAuthor::query()
        .filter(NiAuthor::name.eq("Davey McDave"))
        .eager_load(NiAuthor::posts.with(NiPost::comments))
        .eager_load(NiAuthor::categorizations.with(NiCategorization::category))
        .eager_load(NiAuthor::author_favorites.with(NiAuthorFavorite::favorite_author))
        // Rails orders by `categories.name`, a nested-include table; the query scope offers only
        // the top level, and the one author makes any order the same.
        .order_by(NiAuthor::id)
        .all(&tx)
        .await
        .unwrap();
    let plain: Vec<&NiAuthor> = authors.iter().map(|a| &**a).collect();
    check("L121", &plain);
}
