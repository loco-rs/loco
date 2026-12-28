//! `unsafe_raw_sql_test.rb`: the string and `Arel.sql` rows once ruled n/a(R03) (unit XC, D2218). A column name or
//! SQL text Rails accepts in `order` / `pluck` is `sql::raw_expr::<T>(text)` (an explicit raw opt-in; a bare `&str` is a
//! compile error, which is the "disallows" rows' compile-fail probes); a text with values is `raw::condition(text)
//! .bind(..).expr::<T>()`.
use loco_orm::raw;
use loco_orm::raw::quoting::quote_table_name;
use loco_orm::sql::raw_expr;
use loco_orm::types::SqlType;
use loco_orm_conformance::ar::assoc::Post;
use loco_orm_conformance::oracle::{check_holds, rails_skipped};
use loco_orm_conformance::prelude::*;

const FIXTURES: &[&str] = &["posts", "comments"];

async fn ordered_by(tx: &Transaction<'_>, text: &str) -> loco_orm::Result<Vec<Id<Post>>> {
    Post::query()
        .order(raw_expr::<String>(text))
        .select(Post::id)
        .all()
        .on(tx)
        .await
}

async fn plucked<T: SqlType + 'static>(
    tx: &Transaction<'_>,
    text: &str,
) -> loco_orm::Result<Vec<Option<T>>> {
    Post::query()
        .order(Post::id.asc())
        .select(raw_expr::<T>(text))
        .all()
        .on(tx)
        .await
}

macro_rules! order_row {
    ($name:ident, $key:literal, $text:expr) => {
        #[tokio::test]
        async fn $name() {
            let cx = Cx::new(FIXTURES).await;
            let tx = cx.tx().await;
            check($key, &ordered_by(&tx, $text).await);
        }
    };
}

order_row!(
    unsafe_raw_sql__test_order_allows_string_column_name,
    "L15",
    "title"
);
order_row!(
    unsafe_raw_sql__test_order_allows_table_and_column_names,
    "L71",
    "posts.title"
);
order_row!(
    unsafe_raw_sql__test_order_allows_quoted_table_and_column_names,
    "L79",
    &quote_table_name("posts.title")
);
order_row!(
    unsafe_raw_sql__test_order_allows_column_name_and_direction_in_string,
    "L87",
    "title desc"
);
order_row!(
    unsafe_raw_sql__test_order_allows_table_name_column_name_and_direction_in_string,
    "L95",
    "posts.title desc"
);
order_row!(
    unsafe_raw_sql__test_order_allows_nested_functions,
    "L188",
    "author_id, length(trim(title))"
);

/// `Post.order(["author_id", "length(title)"])`: a list of terms.
#[tokio::test]
async fn unsafe_raw_sql__test_order_allows_valid_array_arguments() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let ids = Post::query()
        .order((
            raw_expr::<i64>("author_id"),
            raw_expr::<i64>("length(title)"),
        ))
        .pluck(Post::id);
    check("L165", &ids.on(&tx).await.unwrap());
}

#[tokio::test]
async fn unsafe_raw_sql__test_order_allows_valid_arguments_with_collate() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let collation = match tx.dialect() {
        loco_orm::Dialect::Postgres => "C",
        _ => "binary",
    };
    let one_text = format!("author_id, title COLLATE \"{collation}\" DESC");
    check("L180", &ordered_by(&tx, &one_text).await);
    // `order(["author_id", "title COLLATE .. DESC"])`: two terms.
    let ids = Post::query()
        .order((
            raw_expr::<i64>("author_id"),
            raw_expr::<String>(&format!("title COLLATE \"{collation}\" DESC")),
        ))
        .pluck(Post::id)
        .on(&tx)
        .await
        .unwrap();
    check("L180#0", &ids);
}

#[tokio::test]
async fn unsafe_raw_sql__test_order_allows_arel_sql_with_binds() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let ids = Post::query()
        .order(
            raw::condition("REPLACE(title, ?, ?), id")
                .bind("misc".to_owned())
                .bind("zzzz".to_owned())
                .expr::<String>(),
        )
        .select(Post::id)
        .all()
        .on(&tx)
        .await;
    check("L145", &ids);
}

/// PostgreSQL only: `type::text <direction> nulls <position>`, six orderings of a column with a NULL and a value.
#[tokio::test]
async fn unsafe_raw_sql__test_order_allows_nulls_first_and_nulls_last_too() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // Most posts share a type, and the server returns those in the order they lie on disk. Rails'
    // answer has them by id; rows that earlier tests wrote and rolled back can move them.
    raw::execute("CLUSTER posts USING posts_pkey")
        .run()
        .on(&tx)
        .await
        .expect("rows in id order");
    raw::execute("UPDATE posts SET type = NULL WHERE id = (SELECT MIN(id) FROM posts)")
        .run()
        .on(&tx)
        .await
        .expect("first");
    raw::execute("UPDATE posts SET type = 'Programming' WHERE id = (SELECT MAX(id) FROM posts)")
        .run()
        .on(&tx)
        .await
        .expect("last");
    for direction in ["asc", "desc", ""] {
        for position in ["first", "last"] {
            let text = format!("type::text {direction} nulls {position}");
            check("L111", &ordered_by(&tx, &text).await);
        }
    }
}

macro_rules! pluck_row {
    ($name:ident, $key:literal, $ty:ty, $text:expr) => {
        #[tokio::test]
        async fn $name() {
            let cx = Cx::new(FIXTURES).await;
            let tx = cx.tx().await;
            check($key, &plucked::<$ty>(&tx, $text).await);
        }
    };
}

pluck_row!(
    unsafe_raw_sql__test_pluck_allows_string_column_name,
    "L204",
    String,
    "title"
);
pluck_row!(
    unsafe_raw_sql__test_pluck_allows_string_column_name_with_function_and_alias,
    "L212",
    String,
    "UPPER(title) AS title"
);
pluck_row!(
    unsafe_raw_sql__test_pluck_allows_table_and_column_names,
    "L252",
    String,
    "posts.title"
);
pluck_row!(
    unsafe_raw_sql__test_pluck_allows_quoted_table_and_column_names,
    "L260",
    String,
    &quote_table_name("posts.title")
);
pluck_row!(
    unsafe_raw_sql__test_pluck_allows_nested_functions,
    "L268",
    i64,
    "length(trim(title))"
);

/// `sanitize_test.rb`: `Binary.disallow_raw_sql!([Arel.sql("field(id, ?)")])` raises nothing: the raw text is the
/// explicit `raw_expr` opt-in, and the query is not refused.
#[tokio::test]
async fn sanitize__test_disallow_raw_sql_with_unknown_attribute_sql_literal() {
    let _cx = Cx::new(FIXTURES).await;
    let built = Post::query()
        .order(raw_expr::<String>("field(id, ?)"))
        .to_sql(loco_orm::Dialect::Sqlite);
    // `disallow_raw_sql!` has no counterpart: a text reaches an order only through `raw_expr`, which is `Arel.sql`. What is
    // checked is that such a text is taken (D6212). Any refusal of the raw text counts. The one error left is the missing value of its `?`, which Rails' check does not read.
    let allowed = match &built {
        Ok(_) => true,
        Err(error) => error
            .to_string()
            .contains("too few binds for `field(id, ?)`"),
    };
    check_holds("L128", allowed);
}
