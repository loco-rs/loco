//! `null_relation_test.rb` (D118).

use loco_orm_conformance::ar::assoc::r1::{Comment, Post};
use loco_orm_conformance::oracle::{check_held, use_test};
use loco_orm_conformance::prelude::*;
use loco_orm_conformance::schema::c::Comment as RawComment;
use loco_orm_conformance::schema::d::Developer;

/// `fixtures :posts, :comments` (`null_relation_test.rb:11`).
const FIXTURES: &[&str] = &["posts", "comments"];

/// `assert_equal [], relation` inside a query count: the trace holds the relation unloaded (its `WHERE (1=0)` text), so
/// the rows it loads are what is asked.
fn check_no_rows(key: &str, rows: loco_orm::Result<Vec<Developer>>) {
    check_held(key, &["assert_equal"], rows.unwrap().is_empty());
}

#[tokio::test]
async fn null_relation__test_null_relation_used_with_constraints() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let post = Post::query()
        .order(Post::id.asc())
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    // `scope = post.comments.merge(Post.none)`: the `none` of another model empties the scope.
    let (n, sql) = capture(
        post.related(Post::comments)
            .merge_none(&Post::query().none())
            .size()
            .on(&tx),
    )
    .await;
    check("L64", &sql.statements.len());
    check("L64/0:assert_equal", &n.unwrap());
}

/// `Developer.none` and `Developer.all.none` (`assert_no_queries`): loading either sends
/// nothing and answers no row.
#[tokio::test]
async fn null_relation__test_none() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (rows, sql) = Box::pin(capture(async {
        (
            Developer::query().none().all().on(&tx).await,
            // `Developer.all.none`: `none` of a relation that is already one.
            Developer::query()
                .scoping()
                .all()
                .none()
                .all()
                .on(&tx)
                .await,
        )
    }))
    .await;
    let (none, all_none) = rows;
    check("L16", &sql.statements.len());
    check_no_rows("L16/0:assert_equal", none);
    check_no_rows("L16/2:assert_equal", all_none);
}

/// `Developer.none.where(name: "David")` (`assert_queries_count(0)`): the filter after `none`
/// still loads nothing.
#[tokio::test]
async fn null_relation__test_none_chainable() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (rows, sql) = capture(
        Developer::query()
            .none()
            .filter(Developer::name.eq("David"))
            .all()
            .on(&tx),
    )
    .await;
    check("L23", &sql.statements.len());
    check_no_rows("L23/0:assert_equal", rows);
}

#[tokio::test]
async fn null_relation__test_none_chained_to_methods_firing_queries_straight_to_db() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (out, sql) = Box::pin(capture(async {
        let plucked = Developer::query()
            .none()
            .select((Developer::id, Developer::name))
            .all()
            .on(&tx)
            .await;
        let deleted = Developer::query().none().delete_all().on(&tx).await;
        let updated = Developer::query()
            .none()
            .change()
            .set(Developer::name, "David")
            .update_all()
            .on(&tx)
            .await;
        // `Developer.none.delete(1)`
        let deleted_one = Developer::query()
            .none()
            .filter_keys([Id::<Developer>::new(1)])
            .delete_all()
            .on(&tx)
            .await;
        let exists = Developer::query()
            .none()
            .contains(Id::<Developer>::new(1))
            .on(&tx)
            .await;
        (plucked, deleted, updated, deleted_one, exists)
    }))
    .await;
    check("L41", &sql.statements.len());
    let (plucked, deleted, updated, deleted_one, exists) = out;
    check("L41/0:assert_equal", &plucked.unwrap());
    check("L41/2:assert_equal", &deleted.unwrap());
    check("L41/4:assert_equal", &updated.unwrap());
    check("L41/6:assert_equal", &deleted_one.unwrap());
    check("L41/8:assert_equal", &exists.unwrap());
}

#[tokio::test]
async fn null_relation__test_null_relation_content_size_methods() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let none = || Developer::query().none();
    let (out, sql) = Box::pin(capture(async {
        (
            none().size().on(&tx).await,
            none().count().on(&tx).await,
            none().is_empty().on(&tx).await,
            none().has_none().on(&tx).await,
            none().exists().on(&tx).await,
            none().exactly_one().on(&tx).await,
            none().many().on(&tx).await,
        )
    }))
    .await;
    check("L51", &sql.statements.len());
    let (size, count, empty, has_none, any, one, many) = out;
    check("L51/0:assert_equal", &size.unwrap());
    check("L51/2:assert_equal", &count.unwrap());
    check("L51/4:assert_equal", &empty.unwrap());
    check("L51/6:assert_equal", &has_none.unwrap());
    check("L51/8:assert_equal", &any.unwrap());
    check("L51/10:assert_equal", &one.unwrap());
    check("L51/12:assert_equal", &many.unwrap());
}

/// `test_null_relation_#{method}` for `:count` and `:sum`. A typed `Id` is not a number to add
/// (SPEC §4.8 `Summable`), so `sum(:id)` is the sum of the integer column `post_id`.
#[tokio::test]
async fn null_relation__test_null_relation_method() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    use_test("test_null_relation_count");
    let (out, sql) = Box::pin(capture(async {
        (
            // A key is never NULL: `count(:id)` counts the rows.
            Comment::query().none().count().on(&tx).await,
            Comment::query()
                .none()
                .group(Comment::post_id)
                .select((Comment::post_id, count_of(Comment::id)))
                .all()
                .on(&tx)
                .await,
        )
    }))
    .await;
    check("L83", &sql.statements.len());
    let (total, grouped) = out;
    check("L83/0:assert_equal", &total.unwrap());
    check("L83/2:assert_equal", &grouped.map(grouped::map));

    use_test("test_null_relation_sum");
    let (out, sql) = Box::pin(capture(async {
        (
            RawComment::query()
                .none()
                .sum(RawComment::post_id)
                .on(&tx)
                .await,
            RawComment::query()
                .none()
                .group(RawComment::post_id)
                .sum(RawComment::post_id)
                .on(&tx)
                .await,
        )
    }))
    .await;
    check("L83", &sql.statements.len());
    let (total, grouped) = out;
    check("L83/0:assert_equal", &total.unwrap());
    check("L83/2:assert_equal", &grouped.map(grouped::map));
}

/// `test_null_relation_#{method}` for `:average`, `:minimum` and `:maximum`. Rails L100 is
/// `Comment.none.average(:id)`; a typed `Id` is not a number to average (SPEC §4.8 `Summable`), so
/// the average is of the integer column `post_id`.
#[tokio::test]
async fn null_relation__test_null_relation_method_2() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    macro_rules! method {
        ($name:literal, $verb:ident, $column:expr) => {{
            use_test(concat!("test_null_relation_", $name));
            let (out, sql) = Box::pin(capture(async {
                (
                    RawComment::query().none().$verb($column).on(&tx).await,
                    RawComment::query()
                        .none()
                        .group(RawComment::post_id)
                        .$verb($column)
                        .on(&tx)
                        .await,
                )
            }))
            .await;
            check("L99", &sql.statements.len());
            let (value, grouped) = out;
            check("L99/0:assert_nil", &value.unwrap());
            check("L99/2:assert_equal", &grouped.map(grouped::map));
        }};
    }
    method!("average", average, RawComment::post_id);
    method!("minimum", minimum, RawComment::id);
    method!("maximum", maximum, RawComment::id);
}

#[tokio::test]
async fn null_relation__test_null_relation_in_where_condition() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let total = Comment::query().count().on(&tx).await.unwrap();
    check("L114", &total);
    // Rails sends the subquery (`IN (SELECT .. WHERE (1=0))`); loco-orm sees the `none` and
    // sends nothing, so the statement is not compared: the count is.
    let n = Comment::filter(Comment::post_id.in_query(Post::query().none().select(Post::id)))
        .count()
        .on(&tx)
        .await;
    check("L115", &n.unwrap());
}

// ---- the async rows (unit DT, D235) ------------------------------------------------------------
//
// Rails' `async_*` calculations return an `ActiveRecord::Promise` (the `assert_async_equal` flag
// is the first nested assertion of each pair) and read `value`. A loco-orm query is already a
// future: `count(&tx)` is the promise and `.await` is `value` (SPEC §4.8), so the flag is
// type-guaranteed and only the values are checked, as `calculations_c3` does.

#[tokio::test]
async fn null_relation__test_async_query_on_null_relation() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (rows, sql) = capture(async {
        let mut loading = Developer::query()
            .none()
            .load_async()
            .on(&tx)
            .await
            .unwrap();
        loading.get().await.cloned()
    })
    .await;
    check("L35", &sql.statements.len());
    // `assert_equal [], relation.load` records the relation as `{"__relation": .., "records": []}`.
    let rows = rows.unwrap();
    check(
        "L35/0:assert_equal",
        &serde_json::json!({ "__relation": "Developer", "records": loco_orm_conformance::ser::Ser::ser(&rows) }),
    );
}

/// What a query started with `load_async` answers.
async fn read_async<T: Send + 'static>(
    started: loco_orm::Result<loco_orm::Loading<'_, T>>,
) -> loco_orm::Result<T> {
    started?.wait().await
}

/// `test_null_relation_#{method}_async` for `:count` and `:sum`: Rails asserts the same of
/// both, and the trace of the first serves the row. The grouped calculation is its select, loaded with
/// `load_async`. `post_id` stands for `:id` in the sum, as in the average below.
#[tokio::test]
async fn null_relation__test_null_relation_method_async() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let none = || RawComment::query().none();
    let (out, sql) = Box::pin(capture(async {
        let mut total = none().count_async().on(&tx).await.unwrap();
        let grouped = none()
            .group(RawComment::post_id)
            .select((RawComment::post_id, count()));
        (
            *total.get().await.unwrap(),
            read_async(grouped.load_async().on(&tx).await).await,
        )
    }))
    .await;
    check("L90#0", &sql.statements.len());
    let (total, grouped) = out;
    check("L90#0/2:assert_equal", &total);
    check("L90#0/6:assert_equal", &grouped.map(grouped::map));

    let (out, sql) = Box::pin(capture(async {
        let mut total = none().sum_async(RawComment::post_id).on(&tx).await.unwrap();
        let grouped = none()
            .group(RawComment::post_id)
            .select((RawComment::post_id, sum(RawComment::post_id)));
        (
            *total.get().await.unwrap(),
            read_async(grouped.load_async().on(&tx).await).await,
        )
    }))
    .await;
    check("L90#0", &sql.statements.len());
    let (total, grouped) = out;
    check("L90#0/2:assert_equal", &total);
    check("L90#0/6:assert_equal", &grouped.map(grouped::map));
}

/// `test_null_relation_#{method}_async` for `:average`, `:minimum` and `:maximum`; `post_id` stands for `:id` in the
/// average (a typed `Id` is not a number), as in the synchronous row above.
#[tokio::test]
async fn null_relation__test_null_relation_method_async_2() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let none = || RawComment::query().none();
    let by_post = || none().group(RawComment::post_id);
    let (out, sql) = Box::pin(capture(async {
        let mut average = none()
            .average_async(RawComment::post_id)
            .on(&tx)
            .await
            .unwrap();
        let grouped = by_post().select((RawComment::post_id, avg(RawComment::post_id)));
        (
            *average.get().await.unwrap(),
            read_async(grouped.load_async().on(&tx).await).await,
        )
    }))
    .await;
    check("L106#0", &sql.statements.len());
    let (average, grouped) = out;
    check("L106#0/2:assert_nil", &average);
    check("L106#0/6:assert_equal", &grouped.map(grouped::map));

    let (out, sql) = Box::pin(capture(async {
        let mut least = none().minimum_async(RawComment::id).on(&tx).await.unwrap();
        let grouped = by_post().select((RawComment::post_id, min(RawComment::id)));
        (
            *least.get().await.unwrap(),
            read_async(grouped.load_async().on(&tx).await).await,
        )
    }))
    .await;
    check("L106#0", &sql.statements.len());
    let (least, grouped) = out;
    check("L106#0/2:assert_nil", &least);
    check("L106#0/6:assert_equal", &grouped.map(grouped::map));

    let (out, sql) = Box::pin(capture(async {
        let mut greatest = none().maximum_async(RawComment::id).on(&tx).await.unwrap();
        let grouped = by_post().select((RawComment::post_id, max(RawComment::id)));
        (
            *greatest.get().await.unwrap(),
            read_async(grouped.load_async().on(&tx).await).await,
        )
    }))
    .await;
    check("L106#0", &sql.statements.len());
    let (greatest, grouped) = out;
    check("L106#0/2:assert_nil", &greatest);
    check("L106#0/6:assert_equal", &grouped.map(grouped::map));
}
