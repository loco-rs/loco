//! `associations/eager_load_nested_include_test.rb` (unit HY, D242): the missing-data row and the polymorphic include row (D449).

use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn associations__eager_load_nested_include__test_include_query() {
    use loco_orm_conformance::ar::assoc::mp::{
        MpCircle, MpNonPolyOne, MpNonPolyTwo, MpPaintColor, MpPaintRecord, MpPaintTexture,
        MpShapeExpression, MpSquare, MpTriangle,
    };
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    // `generate_test_object_graphs`: simple objects, then paints pointing at them, then shape
    // expressions over every (shape, paint) type. Rails samples the types at random; the rows
    // here cycle through all of them, so every statement of the preload runs.
    let (mut circles, mut squares, mut triangles) = (vec![], vec![], vec![]);
    let (mut ones, mut twos) = (vec![], vec![]);
    for _ in 0..50 {
        circles.push(MpCircle::new().create().on(&tx).await.unwrap());
        squares.push(MpSquare::new().create().on(&tx).await.unwrap());
        triangles.push(MpTriangle::new().create().on(&tx).await.unwrap());
        ones.push(MpNonPolyOne::new().create().on(&tx).await.unwrap());
        twos.push(MpNonPolyTwo::new().create().on(&tx).await.unwrap());
    }
    let (mut colors, mut textures) = (vec![], vec![]);
    for i in 0..50 {
        colors.push(
            MpPaintColor::new()
                .set(MpPaintColor::non_poly_one_id, ones[i].id)
                .create()
                .on(&tx)
                .await
                .unwrap(),
        );
        textures.push(
            MpPaintTexture::new()
                .set(MpPaintTexture::non_poly_two_id, twos[i].id)
                .create()
                .on(&tx)
                .await
                .unwrap(),
        );
    }
    for i in 0..100usize {
        let shape = match i % 3 {
            0 => MpShapeExpression::new().set(MpShapeExpression::shape, circles[i % 50].id),
            1 => MpShapeExpression::new().set(MpShapeExpression::shape, squares[i % 50].id),
            _ => MpShapeExpression::new().set(MpShapeExpression::shape, triangles[i % 50].id),
        };
        let paint = if i % 2 == 0 {
            shape.set(MpShapeExpression::paint, colors[i % 50].id)
        } else {
            shape.set(MpShapeExpression::paint, textures[i % 50].id)
        };
        paint.create().on(&tx).await.unwrap();
    }
    // `ShapeExpression.all.merge!(includes: [:shape, { paint: :non_poly }]).to_a`
    let (res, sql) = Box::pin(capture(async {
        MpShapeExpression::query()
            .includes(MpShapeExpression::shape)
            .includes(
                MpShapeExpression::paint
                    .under::<MpPaintColor, _>(MpPaintColor::non_poly)
                    .under::<MpPaintTexture, _>(MpPaintTexture::non_poly),
            )
            .all()
            .on(&tx)
            .await
            .unwrap()
    }))
    .await;
    check("L95", &res.len());
    // The recorded run: the expressions, the three shape tables, the two paint tables, then the
    // two `non_poly` tables (`eager_load_nested_include_test_trace`, L95's statements).
    if sql.statements.len() != 8 {
        panic!("statements: {}", sql.statements.len());
    }
    // `assert_no_queries { each se.paint.non_poly / se.shape not nil }`
    let (seen, sql) = capture(async {
        res.iter().all(|se| {
            let paint = se.paint();
            let non_poly = match paint.as_ref().expect("paint") {
                MpPaintRecord::MpPaintColor(_) => {
                    paint.nested::<MpPaintColor, _>().expect("slot").is_some()
                }
                MpPaintRecord::MpPaintTexture(_) => {
                    paint.nested::<MpPaintTexture, _>().expect("slot").is_some()
                }
            };
            non_poly && se.shape().is_some()
        })
    })
    .await;
    if !seen {
        panic!("a loaded row lacks its nested record");
    }
    if !sql.statements.is_empty() {
        panic!("reading the loaded rows queried");
    }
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
    let author = NiAuthor::new()
        .set(NiAuthor::name, "Davey McDave")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let post = NiPost::new()
        .set(NiPost::author_id, author.id)
        .set(NiPost::title, "Davey Speaks")
        .set(NiPost::body, "Expressive wordage")
        .create()
        .on(&tx)
        .await
        .unwrap();
    NiComment::new()
        .set(NiComment::post_id, post.id)
        .set(NiComment::body, "Inflammatory doublespeak")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let category = NiCategory::query()
        .order(NiCategory::id)
        .first()
        .on(&tx)
        .await
        .unwrap();
    NiCategorization::new()
        .set(NiCategorization::post_id, post.id)
        .set(NiCategorization::author_id, author.id)
        .set(NiCategorization::category_id, category.map(|c| c.id))
        .create()
        .on(&tx)
        .await
        .unwrap();
    let authors = NiAuthor::query()
        .filter(NiAuthor::name.eq("Davey McDave"))
        .eager_load(NiAuthor::posts.includes(NiPost::comments))
        .eager_load(NiAuthor::categorizations.includes(NiCategorization::category))
        .eager_load(NiAuthor::author_favorites.includes(NiAuthorFavorite::favorite_author))
        // Rails orders by `categories.name`, a nested-include table; the query scope offers only
        // the top level, and the one author makes any order the same.
        .order(NiAuthor::id)
        .all()
        .on(&tx)
        .await
        .unwrap();
    let plain: Vec<&NiAuthor> = authors.iter().map(|a| &**a).collect();
    check("L121", &plain);
}
