//! `relations_test.rb`: `DeprecatedAssociationsRelationSimpleTest` and `...ComplexTest` (unit Z1, D131).
//!
//! `assert_deprecated_association` stubs `Associations::Deprecation.report` and checks that it was
//! called with the reflection (model, name) and the context. loco-orm reports each use to the
//! hooks of `Db::on_deprecated_association` (mode `Notify`), so the stub is that hook.
//! Mapping: `includes` / `preload` / `extract_associated` = `.includes(rel)` (Preload context);
//! `joins` = `.joins(rel)`; `left_joins` / `left_outer_joins` / `eager_load` = `.left_joins(rel)`
//! (Join context); `where.associated(..)` = `.joins(rel)` and `is_not_null` on the target's key,
//! `where.missing(..)` = `.left_joins(rel)` and `is_null` (D61: no implicit loads).

use std::sync::{Arc, Mutex};

use loco_orm::{AssociationUse, DeprecatedAssociations, DeprecationMode, UseContext};
use loco_orm_conformance::ar::assoc::z1::*;
use loco_orm_conformance::prelude::*;

type Uses = Arc<Mutex<Vec<AssociationUse>>>;

/// `ActiveRecord::Associations::Deprecation.stub(:report, mock)`.
fn watch(cx: &Cx) -> Uses {
    cx.db()
        .set_deprecated_associations(DeprecatedAssociations::mode(DeprecationMode::Notify));
    let uses = Uses::default();
    let sink = Arc::clone(&uses);
    cx.db()
        .on_deprecated_association(move |u, _| sink.lock().unwrap().push(*u));
    uses
}

/// What the block reported, forgotten for the next block.
fn drain(uses: &Uses) -> Vec<AssociationUse> {
    std::mem::take(&mut *uses.lock().unwrap())
}

/// `assert_deprecated_association(association, model:, context:)`.
fn deprecated(
    seen: &[AssociationUse],
    model: &str,
    association: &str,
    context: UseContext,
) -> bool {
    seen.iter()
        .any(|u| u.association == association && u.model == model && u.context == context)
}

/// `assert_not_deprecated_association(association, model:)` is `refute` of this.
fn reported(seen: &[AssociationUse], model: &str, association: &str) -> bool {
    seen.iter()
        .any(|u| u.association == association && u.model == model)
}

const PRELOAD: UseContext = UseContext::Preload;
const JOIN: UseContext = UseContext::Join;
const fn through(association: &'static str) -> UseContext {
    UseContext::Through {
        association,
        model: "Post",
    }
}

#[tokio::test]
async fn relations__test_associated_reports_deprecated_associations_2() {
    let cx = Cx::new(&["posts", "authors", "author_addresses"]).await;
    let tx = cx.tx().await;
    let uses = watch(&cx);
    Post::query()
        .joins(Post::comments)
        .joins(Post::author_favorites)
        .filter(Comment::id.is_not_null())
        .filter(AuthorFavorite::id.is_not_null())
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L2849", &reported(&drain(&uses), "Post", "tires"));
    Post::query()
        .joins(Post::deprecated_comments)
        .joins(Post::author_favorites)
        .filter(Comment::id.is_not_null())
        .filter(AuthorFavorite::id.is_not_null())
        .all()
        .on(&tx)
        .await
        .unwrap();
    let seen = drain(&uses);
    check(
        "L2853",
        &deprecated(&seen, "Post", "deprecated_comments", JOIN),
    );
    check(
        "L2857",
        &deprecated(
            &seen,
            "Author",
            "deprecated_author_favorites",
            through("author_favorites"),
        ),
    );
}

#[tokio::test]
async fn relations__test_eager_load_reports_deprecated_associations_2() {
    let cx = Cx::new(&["posts", "authors", "author_addresses"]).await;
    let tx = cx.tx().await;
    let uses = watch(&cx);
    Post::query()
        .left_joins(Post::comments)
        .left_joins(Post::author)
        .left_joins(Author::author_favorites)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L2779", &reported(&drain(&uses), "Post", "tires"));
    Post::query()
        .left_joins(Post::deprecated_comments)
        .left_joins(Post::author)
        .left_joins(Author::deprecated_author_favorites)
        .all()
        .on(&tx)
        .await
        .unwrap();
    let seen = drain(&uses);
    check(
        "L2783",
        &deprecated(&seen, "Post", "deprecated_comments", JOIN),
    );
    check(
        "L2787",
        &deprecated(&seen, "Author", "deprecated_author_favorites", JOIN),
    );
}

#[tokio::test]
async fn relations__test_includes_reports_deprecated_associations_2() {
    let cx = Cx::new(&["posts", "authors", "author_addresses"]).await;
    let tx = cx.tx().await;
    let uses = watch(&cx);
    Post::query()
        .includes(Post::comments)
        .includes(Post::author.includes(Author::author_favorites))
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L2765", &reported(&drain(&uses), "Post", "tires"));
    Post::query()
        .includes(Post::deprecated_comments)
        .includes(Post::author.includes(Author::deprecated_author_favorites))
        .all()
        .on(&tx)
        .await
        .unwrap();
    let seen = drain(&uses);
    check(
        "L2769",
        &deprecated(&seen, "Post", "deprecated_comments", PRELOAD),
    );
    check(
        "L2773",
        &deprecated(&seen, "Author", "deprecated_author_favorites", PRELOAD),
    );
}

#[tokio::test]
async fn relations__test_joins_reports_deprecated_associations_2() {
    let cx = Cx::new(&["posts", "authors", "author_addresses"]).await;
    let tx = cx.tx().await;
    let uses = watch(&cx);
    Post::query()
        .joins(Post::comments)
        .joins(Post::author)
        .joins(Author::author_favorites)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L2807", &reported(&drain(&uses), "Post", "tires"));
    Post::query()
        .joins(Post::deprecated_comments)
        .joins(Post::author)
        .joins(Author::deprecated_author_favorites)
        .all()
        .on(&tx)
        .await
        .unwrap();
    let seen = drain(&uses);
    check(
        "L2811",
        &deprecated(&seen, "Post", "deprecated_comments", JOIN),
    );
    check(
        "L2815",
        &deprecated(&seen, "Author", "deprecated_author_favorites", JOIN),
    );
}

#[tokio::test]
async fn relations__test_left_joins_reports_deprecated_associations_2() {
    let cx = Cx::new(&["posts", "authors", "author_addresses"]).await;
    let tx = cx.tx().await;
    let uses = watch(&cx);
    Post::query()
        .left_joins(Post::comments)
        .left_joins(Post::author)
        .left_joins(Author::author_favorites)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L2835", &reported(&drain(&uses), "Post", "tires"));
    Post::query()
        .left_joins(Post::deprecated_comments)
        .left_joins(Post::author)
        .left_joins(Author::deprecated_author_favorites)
        .all()
        .on(&tx)
        .await
        .unwrap();
    let seen = drain(&uses);
    check(
        "L2839",
        &deprecated(&seen, "Post", "deprecated_comments", JOIN),
    );
    check(
        "L2843",
        &deprecated(&seen, "Author", "deprecated_author_favorites", JOIN),
    );
}

#[tokio::test]
async fn relations__test_left_outer_joins_reports_deprecated_associations_2() {
    let cx = Cx::new(&["posts", "authors", "author_addresses"]).await;
    let tx = cx.tx().await;
    let uses = watch(&cx);
    Post::query()
        .left_joins(Post::comments)
        .left_joins(Post::author)
        .left_joins(Author::author_favorites)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L2821", &reported(&drain(&uses), "Post", "tires"));
    Post::query()
        .left_joins(Post::deprecated_comments)
        .left_joins(Post::author)
        .left_joins(Author::deprecated_author_favorites)
        .all()
        .on(&tx)
        .await
        .unwrap();
    let seen = drain(&uses);
    check(
        "L2825",
        &deprecated(&seen, "Post", "deprecated_comments", JOIN),
    );
    check(
        "L2829",
        &deprecated(&seen, "Author", "deprecated_author_favorites", JOIN),
    );
}

#[tokio::test]
async fn relations__test_missing_reports_deprecated_associations_2() {
    let cx = Cx::new(&["posts", "authors", "author_addresses"]).await;
    let tx = cx.tx().await;
    let uses = watch(&cx);
    Post::query()
        .left_joins(Post::comments)
        .left_joins(Post::author_favorites)
        .filter(Comment::id.is_null())
        .filter(AuthorFavorite::id.is_null())
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L2865", &reported(&drain(&uses), "Post", "tires"));
    Post::query()
        .left_joins(Post::deprecated_comments)
        .left_joins(Post::author_favorites)
        .filter(Comment::id.is_null())
        .filter(AuthorFavorite::id.is_null())
        .all()
        .on(&tx)
        .await
        .unwrap();
    let seen = drain(&uses);
    check(
        "L2869",
        &deprecated(&seen, "Post", "deprecated_comments", JOIN),
    );
    check(
        "L2873",
        &deprecated(
            &seen,
            "Author",
            "deprecated_author_favorites",
            through("author_favorites"),
        ),
    );
}

#[tokio::test]
async fn relations__test_preload_reports_deprecated_associations_2() {
    let cx = Cx::new(&["posts", "authors", "author_addresses"]).await;
    let tx = cx.tx().await;
    let uses = watch(&cx);
    Post::query()
        .includes(Post::comments)
        .includes(Post::author.includes(Author::author_favorites))
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L2793", &reported(&drain(&uses), "Post", "tires"));
    Post::query()
        .includes(Post::deprecated_comments)
        .includes(Post::author.includes(Author::deprecated_author_favorites))
        .all()
        .on(&tx)
        .await
        .unwrap();
    let seen = drain(&uses);
    check(
        "L2797",
        &deprecated(&seen, "Post", "deprecated_comments", PRELOAD),
    );
    check(
        "L2801",
        &deprecated(&seen, "Author", "deprecated_author_favorites", PRELOAD),
    );
}

#[tokio::test]
async fn relations__test_associated_reports_deprecated_associations() {
    let cx = Cx::new(&["cars"]).await;
    let tx = cx.tx().await;
    let uses = watch(&cx);
    Car::query()
        .joins(Car::tires)
        .filter(Tire::id.is_not_null())
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L2735", &reported(&drain(&uses), "Car", "tires"));
    Car::query()
        .joins(Car::deprecated_tires)
        .filter(Tire::id.is_not_null())
        .all()
        .on(&tx)
        .await
        .unwrap();
    check(
        "L2739",
        &deprecated(&drain(&uses), "Car", "deprecated_tires", JOIN),
    );
}

#[tokio::test]
async fn relations__test_eager_load_reports_deprecated_associations() {
    let cx = Cx::new(&["cars"]).await;
    let tx = cx.tx().await;
    let uses = watch(&cx);
    Car::query()
        .left_joins(Car::tires)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L2675", &reported(&drain(&uses), "Car", "tires"));
    Car::query()
        .left_joins(Car::deprecated_tires)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check(
        "L2679",
        &deprecated(&drain(&uses), "Car", "deprecated_tires", JOIN),
    );
}

#[tokio::test]
async fn relations__test_extract_associated_reports_deprecated_associations() {
    let cx = Cx::new(&["cars"]).await;
    let tx = cx.tx().await;
    let uses = watch(&cx);
    Car::query()
        .includes(Car::tires)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L2695", &reported(&drain(&uses), "Car", "tires"));
    Car::query()
        .includes(Car::deprecated_tires)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check(
        "L2699",
        &deprecated(&drain(&uses), "Car", "deprecated_tires", PRELOAD),
    );
}

#[tokio::test]
async fn relations__test_includes_reports_deprecated_associations() {
    let cx = Cx::new(&["cars"]).await;
    let tx = cx.tx().await;
    let uses = watch(&cx);
    Car::query()
        .includes(Car::tires)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L2665", &reported(&drain(&uses), "Car", "tires"));
    Car::query()
        .includes(Car::deprecated_tires)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check(
        "L2669",
        &deprecated(&drain(&uses), "Car", "deprecated_tires", PRELOAD),
    );
}

#[tokio::test]
async fn relations__test_joins_reports_deprecated_associations() {
    let cx = Cx::new(&["cars"]).await;
    let tx = cx.tx().await;
    let uses = watch(&cx);
    Car::query().joins(Car::tires).all().on(&tx).await.unwrap();
    check("L2705", &reported(&drain(&uses), "Car", "tires"));
    Car::query()
        .joins(Car::deprecated_tires)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check(
        "L2709",
        &deprecated(&drain(&uses), "Car", "deprecated_tires", JOIN),
    );
}

#[tokio::test]
async fn relations__test_left_joins_reports_deprecated_associations() {
    let cx = Cx::new(&["cars"]).await;
    let tx = cx.tx().await;
    let uses = watch(&cx);
    Car::query()
        .left_joins(Car::tires)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L2725", &reported(&drain(&uses), "Car", "tires"));
    Car::query()
        .left_joins(Car::deprecated_tires)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check(
        "L2729",
        &deprecated(&drain(&uses), "Car", "deprecated_tires", JOIN),
    );
}

#[tokio::test]
async fn relations__test_left_outer_joins_reports_deprecated_associations() {
    let cx = Cx::new(&["cars"]).await;
    let tx = cx.tx().await;
    let uses = watch(&cx);
    Car::query()
        .left_joins(Car::tires)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L2715", &reported(&drain(&uses), "Car", "tires"));
    Car::query()
        .left_joins(Car::deprecated_tires)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check(
        "L2719",
        &deprecated(&drain(&uses), "Car", "deprecated_tires", JOIN),
    );
}

#[tokio::test]
async fn relations__test_missing_reports_deprecated_associations() {
    let cx = Cx::new(&["cars"]).await;
    let tx = cx.tx().await;
    let uses = watch(&cx);
    Car::query()
        .left_joins(Car::tires)
        .filter(Tire::id.is_null())
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L2745", &reported(&drain(&uses), "Car", "tires"));
    Car::query()
        .left_joins(Car::deprecated_tires)
        .filter(Tire::id.is_null())
        .all()
        .on(&tx)
        .await
        .unwrap();
    check(
        "L2749",
        &deprecated(&drain(&uses), "Car", "deprecated_tires", JOIN),
    );
}

#[tokio::test]
async fn relations__test_preload_reports_deprecated_associations() {
    let cx = Cx::new(&["cars"]).await;
    let tx = cx.tx().await;
    let uses = watch(&cx);
    Car::query()
        .includes(Car::tires)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L2685", &reported(&drain(&uses), "Car", "tires"));
    Car::query()
        .includes(Car::deprecated_tires)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check(
        "L2689",
        &deprecated(&drain(&uses), "Car", "deprecated_tires", PRELOAD),
    );
}
