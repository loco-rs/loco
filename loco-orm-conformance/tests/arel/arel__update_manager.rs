//! `arel/update_manager_test.rb`: `UpdateManager` statements, ported as
//! `Query::change()…update_all`. A typed update does not set the key; the raw statement
//! (`loco_orm::raw::update`) does.

use loco_orm_conformance::arel::User;
use loco_orm_conformance::oracle::check_held;
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn arel__update_manager__test_set_updates_with_null() {
    let cx = Cx::arel().await;
    let update = User::query()
        .all_rows()
        .change()
        .set(User::name, None::<String>);
    let (n, sql) = capture(update.update_all().on(cx.db())).await;
    n.expect("update");
    // Rails inlines NULL; loco-orm binds `None`.
    check_sql("L82", &sql);
}

#[tokio::test]
async fn arel__update_manager__test_should_not_quote_sql_literals() {
    let cx = Cx::arel().await;
    // Rails' `BindParam` is a `?`; a typed value binds, so `SET "name" = ?`.
    let update = User::query()
        .all_rows()
        .change()
        .set(User::name, Some("x".to_string()));
    let (n, sql) = capture(update.update_all().on(cx.db())).await;
    n.expect("update");
    check_sql("L12", &sql);
}

#[tokio::test]
async fn arel__update_manager__test_set_takes_a_string() {
    let cx = Cx::arel().await;
    // `um.set Nodes::SqlLiteral.new "foo = bar"`: compiled, `foo` is no column of users (D3515).
    let q = loco_orm::raw::update("users").set_sql("foo = bar");
    check_sql(
        "L90",
        &loco_orm_conformance::sql::Sql::of(&q, cx.db().dialect()),
    );
}

#[tokio::test]
async fn arel__update_manager__test_table_chains() {
    let cx = Cx::arel().await;
    // `um.table(table)` returns the manager: `UPDATE "users"`
    let q = loco_orm::raw::update("users");
    check_node_sql(
        "L119",
        &loco_orm_conformance::sql::Sql::of(&q, cx.db().dialect()),
    );
}

#[tokio::test]
async fn arel__update_manager__test_where_chains() {
    let cx = Cx::arel().await;
    // `um.where(table["id"].eq(1))` returns the manager; the condition is the typed one, written in place
    let cond = User::filter(User::id.eq(Id::new(1)))
        .to_sql_inline(cx.db().dialect())
        .unwrap();
    let text = cond.split_once(" WHERE ").unwrap().1.to_owned();
    let q = loco_orm::raw::update("users").where_sql(&text);
    check_node_sql(
        "L151",
        &loco_orm_conformance::sql::Sql::of(&q, cx.db().dialect()),
    );
}

#[tokio::test]
async fn arel__update_manager__test_table_generates_an_update_statement() {
    let cx = Cx::arel().await;
    // `um.table table`
    let q = loco_orm::raw::update("users");
    check_subject_sql(0, &Sql::of(&q, cx.db().dialect()));
    check("L114", &Sql::of(&q, cx.db().dialect()).statements[0]);
}

#[tokio::test]
async fn arel__update_manager__test_where_generates_a_where_clause() {
    let cx = Cx::arel().await;
    // `um.where table[:id].eq(1)`
    let cond = User::filter(User::id.eq(Id::new(1)))
        .to_sql_inline(cx.db().dialect())
        .unwrap();
    let text = cond.split_once(" WHERE ").unwrap().1.to_owned();
    let q = loco_orm::raw::update("users").where_sql(&text);
    check_subject_sql(1, &Sql::of(&q, cx.db().dialect()));
    check("L142", &Sql::of(&q, cx.db().dialect()).statements[0]);
}

#[tokio::test]
async fn arel__update_manager__test_handles_limit_properly() {
    let cx = Cx::arel().await;
    // `um.key = "id"; um.take 10; um.set [[name, nil]]`: the limit goes into the `IN (SELECT ..)` of the key.
    // Rails' text has the key as a string literal, which the raw statement repeats.
    let sub = loco_orm::raw::select_text()
        .project("'id'")
        .from_sql("\"users\"")
        .limit(10);
    let q = loco_orm::raw::update("users")
        .set_sql("\"name\" = NULL")
        .where_sql(&format!("('id') IN ({})", sub.to_sql()));
    check_sql("L22", &Sql::of(&q, cx.db().dialect()));
    // The same limit on a typed update, bound.
    let update = User::query()
        .limit(10)
        .change()
        .set(User::name, None::<String>);
    let (n, sql) = capture(update.update_all().on(cx.db())).await;
    n.expect("update");
    let limited = sql.only().contains(" IN (SELECT ") && sql.only().contains(" LIMIT ");
    let binds = format!("{:?}", sql.binds);
    check_held("L22#0", &["assert_match"], limited && binds.contains("10"));
}

/// `users` with the posts the grouped updates join.
#[model(table_name = "users")]
#[has_many(posts: GroupedPost, foreign_key = user_id)]
pub struct GroupedUser {
    pub id: Id<GroupedUser>,
    pub name: Option<String>,
}

#[model(table_name = "posts")]
#[belongs_to(user: GroupedUser, foreign_key = user_id)]
pub struct GroupedPost {
    pub id: Id<GroupedPost>,
    pub user_id: Id<GroupedUser>,
}

/// `um.table(users JOIN posts); um.group(["posts.id"]); um.having("count(posts.id) >= 2")` as a typed
/// update: the text of its `GROUP BY` list and of its `HAVING`, the bound count written after it.
/// Arel compiles nothing here, and `posts` is not in its schema, so only the statement is read.
async fn grouped_update(cx: &Cx) -> (Vec<String>, String) {
    let update = GroupedUser::query()
        .joins(GroupedUser::posts)
        .group(GroupedPost::id)
        .having(count_of(GroupedPost::id).ge(2))
        .change()
        .set(GroupedUser::name, "x");
    let (_, sql) = capture(update.update_all().on(cx.db())).await;
    let text = sql.only().replace('"', "");
    let (_, rest) = text.split_once(" GROUP BY ").unwrap();
    let (group, having) = rest.split_once(" HAVING ").unwrap();
    (
        group.split(", ").map(str::to_owned).collect(),
        // The count is the last bind.
        format!(
            "{} {:?}",
            having.trim_end_matches([')', '?', '$', '1', '2']),
            sql.binds[0].last().unwrap()
        ),
    )
}

#[tokio::test]
async fn arel__update_manager__test_having_sets_having() {
    let cx = Cx::arel().await;
    let (_, having) = grouped_update(&cx).await;
    check_held(
        "L36",
        &["assert_equal"],
        having == "COUNT(posts.id) >=  I64(2)",
    );
}

#[tokio::test]
async fn arel__update_manager__test_group_adds_columns_to_the_ast_when_group_value_is_a_string() {
    let cx = Cx::arel().await;
    // A grouping names a typed column, whichever way Rails is given it.
    let (group, having) = grouped_update(&cx).await;
    check("L51", &group.len());
    check_held("L53", &["assert_kind_of"], group == ["posts.id"]);
    check("L54", &group[0]);
    check_held(
        "L55",
        &["assert_equal"],
        having == "COUNT(posts.id) >=  I64(2)",
    );
}

#[tokio::test]
async fn arel__update_manager__test_group_adds_columns_to_the_ast_when_group_value_is_a_symbol() {
    let cx = Cx::arel().await;
    // A grouping names a typed column, whichever way Rails is given it.
    let (group, having) = grouped_update(&cx).await;
    check("L68", &group.len());
    check_held("L70", &["assert_kind_of"], group == ["posts.id"]);
    check("L71", &group[0]);
    check_held(
        "L72",
        &["assert_equal"],
        having == "COUNT(posts.id) >=  I64(2)",
    );
}

#[tokio::test]
async fn arel__update_manager__test_set_takes_a_list_of_lists() {
    let cx = Cx::arel().await;
    // `um.set [[table[:id], 1], [table[:name], "hello"]]`: a typed update refuses the key, the raw statement
    // takes one assignment after another.
    use loco_orm::raw::quoting::{quote, quote_column_name};
    let dialect = cx.db().dialect();
    let values = [
        ("id", loco_orm::types::Bind::I64(1)),
        ("name", loco_orm::types::Bind::Text("hello".into())),
    ];
    let q = values
        .iter()
        .fold(loco_orm::raw::update("users"), |q, (column, value)| {
            let value = quote(value, dialect).unwrap();
            q.set_sql(&format!("{} = {value}", quote_column_name(column)))
        });
    check_sql("L98", &Sql::of(&q, dialect));
}

#[tokio::test]
async fn arel__update_manager__test_table_generates_an_update_statement_with_joins() {
    let cx = Cx::arel().await;
    // `um.table(users JOIN posts)`, a join with no condition. Arel writes no `SET` here and its text differs by
    // database, so what is compared is the updated table and the join. `posts` is not in Arel's schema, so only
    // the statement is read.
    let update = User::query()
        .joins_sql("INNER JOIN \"posts\"")
        .all_rows()
        .change()
        .set(User::name, Some("x".to_string()));
    let (_, sql) = capture(update.update_all().on(cx.db())).await;
    let text = sql.only();
    check_held(
        "L132",
        &["assert_equal"],
        text.starts_with("UPDATE \"users\"") && text.contains(" INNER JOIN \"posts\""),
    );
}
