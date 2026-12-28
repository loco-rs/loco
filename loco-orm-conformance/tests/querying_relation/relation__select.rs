//! `relation/select_test.rb` (D118).

use loco_orm::sql::raw_expr;
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn relation__select__test_merging_select_from_different_model() {
    // `posts.merge(comments.select(:body))` adds a column of the merged-in model to the select
    // list: `Select::merge_select` appends the other projection's columns, adds its conditions
    // and answers the rows of both projections.
    let cx = Cx::new(&["posts", "comments"]).await;
    let tx = cx.tx().await;
    let posts = Post::query()
        .joins(Post::comments)
        .select((Post::id, Post::title));
    let comments = Comment::filter(Comment::body.eq("Thank you for the welcome"));
    // `comments.select(:body)`, then `comments.select("comments.body")`, whose text is read as nullable.
    let by_column = posts
        .clone()
        .merge_select(comments.clone().select(Comment::body))
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let by_text = posts
        .merge_select(comments.select(raw_expr::<String>("comments.body")))
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let found = [(by_column.0, Some(by_column.1)), by_text];
    for (n, ((id, title), body)) in found.into_iter().enumerate() {
        let sfx = if n == 0 {
            String::new()
        } else {
            format!("#{n}")
        };
        check(&format!("L166{sfx}"), &id);
        check(&format!("L167{sfx}"), &title);
        check(&format!("L168{sfx}"), &body);
    }
}

// ---- `reselect` (unit DS, D217) ----------------------------------------------------------------
//
// `reselect` replaces the select list; a typed projection is built by one `select`, so the
// replaced list is never written. The rows compare the text of the statement.

use loco_orm_conformance::ar::assoc::mg::PostWithDefaultSelect;
use loco_orm_conformance::ar::assoc::{Comment, Post};
use loco_orm_conformance::ar::ds::TitleAs;

#[tokio::test]
async fn relation__select__test_reselect() {
    let cx = Cx::new(&["posts", "comments"]).await;
    let tx = cx.tx().await;
    // `Post.select(:title, :body).reselect(:title)`.
    let q = Post::query()
        .select((Post::title, Post::body))
        .reselect(Post::title);
    // Both sides are the recorded text: the plain select and the reselected one.
    let expected = Post::query().select(Post::title);
    check("L120#0", &expected.to_sql_inline(tx.dialect()));
    check("L120#0", &q.to_sql_inline(tx.dialect()));
}

#[tokio::test]
async fn relation__select__test_reselect_with_default_scope_select() {
    let cx = Cx::new(&["posts"]).await;
    let tx = cx.tx().await;
    // `PostWithDefaultSelect`: `default_scope { select(:author_id) }`; `reselect(:title)` replaces it.
    let q = PostWithDefaultSelect::query().reselect(PostWithDefaultSelect::title);
    // Both sides are the recorded text: the plain select and the reselected one.
    let expected = Post::query().select(Post::title);
    check("L127#0", &expected.to_sql_inline(tx.dialect()));
    check("L127#0", &q.to_sql_inline(tx.dialect()));
}

#[tokio::test]
async fn relation__select__test_reselect_with_hash_argument() {
    let cx = Cx::new(&["posts", "comments"]).await;
    let tx = cx.tx().await;
    // `Post.select(:title, :body).reselect(:title, posts: { title: :post_title })`: the table-keyed
    // hash is the column of `Post` under a name.
    let q = Post::query()
        .select((Post::title, Post::body))
        .reselect((Post::title, Post::title.as_(TitleAs::post_title)));
    // Both sides are the recorded text: the plain select and the reselected one.
    let expected = Post::query().select((Post::title, Post::title.as_(TitleAs::post_title)));
    check("L133#0", &expected.to_sql_inline(tx.dialect()));
    check("L133#0", &q.to_sql_inline(tx.dialect()));
}

#[tokio::test]
async fn relation__select__test_reselect_with_one_level_hash_argument() {
    let cx = Cx::new(&["posts", "comments"]).await;
    let tx = cx.tx().await;
    // `Post.select(:title, :body).reselect(:title, title: :post_title)`: the one-level hash names
    // a column of the model itself; a reselect of a reselect keeps only the last list.
    let q = Post::query()
        .select((Post::title, Post::body))
        .reselect(Post::title)
        .reselect((Post::title, Post::title.as_(TitleAs::post_title)));
    // Both sides are the recorded text: the plain select and the reselected one.
    let expected = Post::query().select((Post::title, Post::title.as_(TitleAs::post_title)));
    check("L139#0", &expected.to_sql_inline(tx.dialect()));
    check("L139#0", &q.to_sql_inline(tx.dialect()));
}

// ---- the hash argument and the extra select (unit HY, D242) -----------------------------------
//
// `select("UPPER(title)" => :title, posts: { title: :post_title })` names each entry of the list: a
// typed entry is `expr.as_(Shape::name)`, and the row is the tuple of the entries.

use loco_orm::sql::upper;
use loco_orm_conformance::ar::assoc::hy::{CommentsWithExtend, HyFew, HyReserved, HySel, HyTwo};

#[tokio::test]
async fn relation__select__test_select_with_hash_argument() {
    let cx = Cx::new(&["posts", "comments"]).await;
    let tx = cx.tx().await;
    // `Post.select("UPPER(title)" => :title, posts: { title: :post_title }).first`.
    let row = Post::query()
        .order(Post::id.asc())
        .select((
            upper(Post::title).as_(HySel::title),
            Post::title.as_(HySel::post_title),
        ))
        .first()
        .on(&tx)
        .await;
    let row = row.unwrap();
    check("L30", &row.as_ref().map(|r| r.0.clone()));
    check("L31", &row.as_ref().map(|r| r.1.clone()));
}

#[tokio::test]
async fn relation__select__test_select_with_reserved_words_aliases() {
    let cx = Cx::new(&["posts", "comments"]).await;
    let tx = cx.tx().await;
    // `Post.select("UPPER(title)" => :from, title: :group).first`: `from` and `group` are names
    // the statement quotes.
    let row = Post::query()
        .order(Post::id.asc())
        .select((
            upper(Post::title).as_(HyReserved::from_),
            Post::title.as_(HyReserved::group_),
        ))
        .first()
        .on(&tx)
        .await;
    let row = row.unwrap();
    check("L37", &row.as_ref().map(|r| r.0.clone()));
    check("L38", &row.as_ref().map(|r| r.1.clone()));
}

#[tokio::test]
async fn relation__select__test_select_with_one_level_hash_argument() {
    let cx = Cx::new(&["posts", "comments"]).await;
    let tx = cx.tx().await;
    // `Post.select("UPPER(title)" => :title, title: :post_title).first`: the column of the model
    // itself, without the table key.
    let row = Post::query()
        .order(Post::id.asc())
        .select((
            Post::title.as_(HySel::post_title),
            upper(Post::title).as_(HySel::title),
        ))
        .first()
        .on(&tx)
        .await;
    let row = row.unwrap();
    check("L44", &row.as_ref().map(|r| r.1.clone()));
    check("L45", &row.as_ref().map(|r| r.0.clone()));
}

#[tokio::test]
async fn relation__select__test_select_with_hash_argument_with_few_tables() {
    let cx = Cx::new(&["posts", "comments"]).await;
    let tx = cx.tx().await;
    // `Post.joins(:comments).select(:title, posts: { title: :post_title },
    //  comments: { body: :comment_body }).take`.
    let row = Post::query()
        .joins(Post::comments)
        .order((Post::id.asc(), Comment::id.asc()))
        .select((
            Post::title,
            Post::title.as_(HyFew::post_title),
            Comment::body.as_(HyFew::comment_body),
        ))
        .first()
        .on(&tx)
        .await;
    let row = row.unwrap();
    check("L113", &row.as_ref().map(|r| r.1.clone()));
    check("L114", &row.as_ref().map(|r| r.2.clone()));
    check("L115", &row.as_ref().map(|r| r.0.clone()));
}

#[tokio::test]
async fn relation__select__test_select_with_hash_and_table_alias() {
    let cx = Cx::new(&["posts", "comments"]).await;
    let tx = cx.tx().await;
    // `Post.joins(:comments, :comments_with_extend).select(:title, posts: { title: :post_title },
    //  comments: { body: :comment_body }, comments_with_extend: { body: :comment_body_2 }).take`:
    // the second read of `comments` is an alias type.
    // `take` has no order: the recorded pair is the database's first join row (SQLite pairs the
    // first comment with the second, PostgreSQL with itself), so the order says which.
    let second = match tx.dialect() {
        loco_orm::Dialect::Postgres => CommentsWithExtend::col(Comment::id).asc(),
        _ => CommentsWithExtend::col(Comment::id).desc(),
    };
    let row = Post::query()
        .joins(Post::comments)
        .join_alias::<CommentsWithExtend, _, _>(Post::comments)
        .order((Post::id.asc(), Comment::id.asc(), second))
        .select((
            Post::title,
            Post::title.as_(HyTwo::post_title),
            Comment::body.as_(HyTwo::comment_body),
            CommentsWithExtend::col(Comment::body).as_(HyTwo::comment_body_2),
        ))
        .first()
        .on(&tx)
        .await;
    let row = row.unwrap();
    check("L90#0", &row.as_ref().map(|r| r.0.clone()));
    check("L90#0", &row.as_ref().map(|r| r.1.clone()));
    check("L91", &row.as_ref().map(|r| r.2.clone()));
    check("L92", &row.as_ref().map(|r| r.3.clone()));
}

#[tokio::test]
async fn relation__select__test_type_casted_extra_select_with_eager_loading() {
    // `Post.select("posts.id * 1.1 AS foo").eager_load(:comments).order(:id).first` reads each
    // record with the extra attribute `foo`: `Query::all_with` leads the select list with the
    // projection and answers each loaded record beside the value of its first joined row.
    let cx = Cx::new(&["posts", "comments"]).await;
    let tx = cx.tx().await;
    let rows = Post::query()
        .eager_load(Post::comments)
        .order(Post::id.asc())
        .limit(1)
        .all_with(loco_orm::sql::cast::<f64, _>(Post::id) * 1.1_f64)
        .on(&tx)
        .await
        .unwrap();
    let foo = rows.first().map(|(_, foo)| *foo);
    check("L174", &foo);
}

/// `Post` with `enumerate_columns_in_select_statements = true` (`#[model(enumerate_columns)]`).
#[model(table_name = "posts", enumerate_columns)]
pub struct EnumeratedPost {
    pub id: Id<EnumeratedPost>,
    pub author_id: Option<i64>,
    pub title: String,
    pub body: String,
    #[column(name = "type")]
    pub type_: Option<String>,
    #[column(default)]
    pub legacy_comments_count: Option<i32>,
    #[column(default)]
    pub taggings_with_delete_all_count: Option<i32>,
    #[column(default)]
    pub taggings_with_destroy_count: Option<i32>,
    #[column(default)]
    pub tags_count: Option<i32>,
    #[column(default)]
    pub indestructible_tags_count: Option<i32>,
    #[column(default)]
    pub tags_with_destroy_count: Option<i32>,
    #[column(default)]
    pub tags_with_nullify_count: Option<i32>,
    pub deleted_at: Option<NaiveDateTime>,
}

#[tokio::test]
async fn relation__select__test_enumerate_columns_in_select_statements() {
    // `Post.enumerate_columns_in_select_statements = true; sql = Post.all.to_sql`, then
    // `assert_includes sql, column_name` for each of `Post.column_names`. `to_sql` writes
    // `"posts".*` unless the model is `#[model(enumerate_columns)]` (`EnumeratedPost`).
    let cx = Cx::new(&["posts"]).await;
    let tx = cx.tx().await;
    let sql = EnumeratedPost::query().to_sql_inline(tx.dialect()).unwrap();
    for (i, column) in EnumeratedPost::COLUMNS.iter().enumerate() {
        let pattern = format!("\"posts\"\\.\"{}\"", column.name);
        loco_orm_conformance::oracle::check_match(&format!("L200#{i}"), &sql, &pattern);
    }
}
