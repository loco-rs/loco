//! Unit Q3 (D162): rows whose Rails behaviour loco-orm cannot yet express. Each is a `known_gap`
//! with a GAPS-PP.md row; the KPIs count it as not passing.

use loco_orm_conformance::ar::assoc::cw::{CwDeveloper, CwProject, CwProjectParams};
use loco_orm_conformance::ar::inc::{
    InReader, PostWithIncludesDefaultScope, PostWithPreloadDefaultScope,
};
use loco_orm_conformance::ar::kq::{KqBook, KqOrder};
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn relations__test_preloading_with_associations_default_scopes_and_merges() {
    let cx = Cx::new(&["authors", "author_addresses", "topics", "posts", "comments"]).await;
    let tx = cx.tx().await;
    // `post = Post.create! title: "Uhuu", body: "body"`, `reader = Reader.create! post_id:, person_id: 1`.
    let post = PostWithPreloadDefaultScope::new()
        .set(PostWithPreloadDefaultScope::title, "Uhuu")
        .set(PostWithPreloadDefaultScope::body, "body")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let reader = InReader::new()
        .set(InReader::post_id, i32::try_from(*post.id.get()).unwrap())
        .set(InReader::person_id, 1)
        .create()
        .on(&tx)
        .await
        .unwrap();

    // `PostWithPreloadDefaultScope.all.merge(preload(:readers).joins(:readers).where(title: "Uhuu"))`: the default
    // scope of both sides preloads the readers. A query names a relation it loads once, so each side is
    // merged with the other one stripped of its loads.
    let rel = || {
        PostWithPreloadDefaultScope::query()
            .joins(PostWithPreloadDefaultScope::readers)
            .filter(PostWithPreloadDefaultScope::title.eq("Uhuu"))
            .unscope_loads()
    };
    let scoped = PostWithPreloadDefaultScope::query().merge(rel());
    let result = scoped.all().on(&tx).await.unwrap();
    let (readers, sql) = capture(async { result[0].readers().to_vec() }).await;
    check("L744", &sql.statements.len());
    check("L744/0:assert_equal", &readers);
    check("L744/0:assert_equal", &[&reader]);
    check("L744/3:assert_equal", &sql.statements.len());
    let bare = PostWithPreloadDefaultScope::query().unscope_loads();
    let merged = bare.merge(rel().preload(PostWithPreloadDefaultScope::readers));
    let result = merged.all().on(&tx).await.unwrap();
    check("L744/0:assert_equal", &result[0].readers().to_vec());

    // `PostWithIncludesDefaultScope.all.merge(includes(:readers).where(title: "Uhuu"))`.
    let rel = || {
        PostWithIncludesDefaultScope::query()
            .filter(PostWithIncludesDefaultScope::title.eq("Uhuu"))
            .unscope_loads()
    };
    let scoped = PostWithIncludesDefaultScope::query().merge(rel());
    let result = scoped.all().on(&tx).await.unwrap();
    let (readers, sql) = capture(async { result[0].readers().to_vec() }).await;
    check("L751", &sql.statements.len());
    check("L751/0:assert_equal", &readers);
    check("L751/3:assert_equal", &sql.statements.len());
    let bare = PostWithIncludesDefaultScope::query().unscope_loads();
    let merged = bare.merge(rel().includes(PostWithIncludesDefaultScope::readers));
    let result = merged.all().on(&tx).await.unwrap();
    check("L751/0:assert_equal", &result[0].readers().to_vec());
}

#[tokio::test]
async fn relations__test_create_with_nested_attributes() {
    // `Developer.where(name: "Aaron").create_with(projects_attributes: [{ name: "p1" }]).create!`.
    let cx = Cx::new(&["developers", "projects", "developers_projects"]).await;
    let tx = cx.tx().await;
    let before = CwProject::query().count().on(&tx).await.unwrap();
    let params: Vec<CwProjectParams> = serde_json::from_str(r#"[{"name": "p1"}]"#).unwrap();
    CwDeveloper::query()
        .filter(CwDeveloper::name.eq("Aaron"))
        .create_with_nested(CwDeveloper::projects, params)
        .create(CwDeveloper::new())
        .on(&tx)
        .await
        .unwrap();
    let after = CwProject::query().count().on(&tx).await.unwrap();
    check("L1755/1:assert_equal", &(after - before));
}

#[tokio::test]
async fn relations__test_find_or_initialize_by_with_cpk_association() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    // `order1 = Cpk::Order.create!(id: [1, 1])`, `order2 = Cpk::Order.create!(id: [1, 2])`.
    let order1 = KqOrder::new()
        .set(KqOrder::shop_id, Some(1))
        .set(KqOrder::id, 1)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let order2 = KqOrder::new()
        .set(KqOrder::shop_id, Some(1))
        .set(KqOrder::id, 2)
        .create()
        .on(&tx)
        .await
        .unwrap();
    // `Cpk::Book.create!(id: [2, 1], order: order1)`.
    order1
        .assoc(KqOrder::books)
        .create(KqBook::new().set(KqBook::author_id, 2).set(KqBook::id, 1))
        .on(&tx)
        .await
        .unwrap();
    // `Cpk::Book.find_or_initialize_by(order: order2)`: no book of order2, so one is built with the order's
    // composite key, and `book.order` reads it.
    let book = KqBook::query()
        .find_or_initialize_by(KqBook::order.is(&order2).unwrap(), KqBook::new())
        .on(&tx)
        .await
        .unwrap();
    let OrNew::New(book) = book else {
        panic!("a book of order2 was found");
    };
    let order = book.related(KqBook::order).take().on(&tx).await.unwrap();
    check("L1743", &order);
}
