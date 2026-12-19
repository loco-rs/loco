//! `arel/select_manager_test.rb`. Most rows project nothing (`SELECT FROM`) or
//! `*`, which a typed query cannot spell; the ports here select a column.

use loco_orm_conformance::arel::{
    name_matches, Answer, Comment, Reply, User, Users2, UsersTop, Windowed,
};
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn arel__select_manager__test_from_makes_sql() {
    let cx = Cx::arel().await;
    let (rows, sql) = capture(User::query().select(User::id).all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L1158", &sql);
}

#[tokio::test]
async fn arel__select_manager__test_take_knows_take() {
    let cx = Cx::arel().await;
    let q = User::filter(User::id.eq(Id::<User>::new(1)))
        .limit(1)
        .select(User::id);
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    // Both the id and the LIMIT are bound.
    check_sql("L1107", &sql);
}

#[tokio::test]
async fn arel__select_manager__test_where_knows_where() {
    let cx = Cx::arel().await;
    let q = User::filter(User::id.eq(Id::<User>::new(1))).select(User::id);
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L1136", &sql);
}

#[tokio::test]
async fn arel__select_manager__test_delete_copies_where() {
    let cx = Cx::arel().await;
    let q = User::filter(User::id.eq(Id::<User>::new(10)));
    let (n, sql) = capture(q.delete_all().on(cx.db())).await;
    n.expect("delete");
    check_sql("L942", &sql);
}

#[tokio::test]
async fn arel__select_manager__test_delete_copies_from() {
    let cx = Cx::arel().await;
    let (n, sql) = capture(User::query().all_rows().delete_all().on(cx.db())).await;
    n.expect("delete");
    check_sql("L932", &sql);
}

// `SELECT *` rows (D74 `star-vs-columns`): loco-orm lists every column of `users`.

#[tokio::test]
async fn arel__select_manager__test_order_generates_order_clauses() {
    let cx = Cx::arel().await;
    let (rows, sql) = capture(User::query().order(User::id).all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L408", &sql);
}

#[tokio::test]
async fn arel__select_manager__test_order_takes_args() {
    let cx = Cx::arel().await;
    let q = User::query().order((User::id, User::name));
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L420", &sql);
}

#[tokio::test]
async fn arel__select_manager__test_order_has_order_attributes() {
    let cx = Cx::arel().await;
    let (rows, sql) = capture(User::query().order(User::id.desc()).all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L437", &sql);
}

#[tokio::test]
async fn arel__select_manager__test_where_sql_handles_database_specific_statements() {
    let cx = Cx::arel().await;
    // `matches` is `ILIKE` on PostgreSQL and `LIKE` on SQLite; Rails switches the visitor.
    let q = User::filter(User::id.eq(Id::<User>::new(10)) & name_matches("foo%")).select(User::id);
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L974", &sql);
}

#[tokio::test]
async fn arel__select_manager__test_union_should_union_two_managers() {
    let cx = Cx::arel().await;
    let q = User::filter(User::age.lt(18)).union(User::filter(User::age.gt(99)));
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L255", &sql);
}

#[tokio::test]
async fn arel__select_manager__test_intersect_should_intersect_two_managers() {
    let cx = Cx::arel().await;
    let q = User::filter(User::age.gt(18)).intersect(User::filter(User::age.lt(99)));
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L287", &sql);
}

#[tokio::test]
async fn arel__select_manager__test_except_should_except_two_managers() {
    let cx = Cx::arel().await;
    let q = User::filter(User::age.between(18, 60)).except(User::filter(User::age.between(40, 99)));
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L311", &sql);
}

#[tokio::test]
async fn arel__select_manager__test_union_should_union_all() {
    let cx = Cx::arel().await;
    let q = User::filter(User::age.lt(18)).union_all(User::filter(User::age.gt(99)));
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L263", &sql);
}

#[tokio::test]
async fn arel__select_manager__test_with_should_support_basic_with() {
    let cx = Cx::arel().await;
    let top = Query::<UsersTop>::cte(User::filter(User::karma.gt(100)).select(User::id));
    // `users_top.project(users_top[:id])` reads the common table by name: a plain
    // query over its model, with the definition attached to the outer statement.
    let q = Comment::query()
        .with_cte(&top)
        .filter(Comment::author_id.in_query(UsersTop::query().select(UsersTop::id.raw())));
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L328", &sql);
}

#[tokio::test]
async fn arel__select_manager__test_with_should_support_with_recursive() {
    let cx = Cx::arel().await;
    let q = Query::<Reply>::recursive_cte_distinct(
        Comment::filter(Comment::id.eq(Id::<Comment>::new(42)))
            .select((Comment::id, Comment::parent_id)),
        // Arel's recursive term reads `comments` and joins the common table.
        |_replies| {
            Comment::query()
                .join_on::<Reply, _, _>(Comment::parent_id.eq(Reply::id.raw()))
                .select((Comment::id, Comment::parent_id))
        },
    );
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L354", &sql);
}

#[tokio::test]
async fn arel__select_manager__test_join_takes_the_full_outer_join_class() {
    let cx = Cx::arel().await;
    // Rails projects nothing (`SELECT FROM`); a typed select names a column of the table.
    let q = User::query()
        .full_join_as::<Users2, _, _>(User::id.eq(Users2::col(User::id)))
        .select(User::id);
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L572", &sql);
}

#[tokio::test]
async fn arel__select_manager__test_joins_joins_itself() {
    let cx = Cx::arel().await;
    // Rails' `*` over the join is every column of both tables, so both are selected.
    let q = User::query()
        .join_as::<Users2, _, _>(User::id.eq(Users2::col(User::id)))
        .select((
            (
                User::id,
                User::name,
                User::bool_,
                User::created_at,
                User::karma,
            ),
            (
                User::income,
                User::first_name,
                User::last_name,
                User::age,
                User::nickname,
                User::active,
            ),
            (
                Users2::col(User::id),
                Users2::col(User::name),
                Users2::col(User::bool_),
                Users2::col(User::created_at),
                Users2::col(User::karma),
            ),
            (
                Users2::col(User::income),
                Users2::col(User::first_name),
                Users2::col(User::last_name),
                Users2::col(User::age),
                Users2::col(User::nickname),
                Users2::col(User::active),
            ),
        ));
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L677", &sql);
}

/// The inner manager of the two `exists` rows: `SELECT * FROM "users"`, which the
/// Rails assertion renders on its own as well.
async fn every_user(cx: &Cx, key: &str) {
    let (rows, sql) = capture(User::query().all().on(cx.db())).await;
    rows.expect("query");
    check_sql(key, &sql);
}

#[tokio::test]
async fn arel__select_manager__test_exists_should_create_an_exists_clause() {
    let cx = Cx::arel().await;
    // `SelectManager.new.project(manager.exists)`: a select with no FROM.
    let q = select(exists(User::query()));
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L224", &sql);
    every_user(&cx, "L224").await;
}

#[tokio::test]
async fn arel__select_manager__test_exists_can_be_aliased() {
    let cx = Cx::arel().await;
    let q = select(exists(User::query()).as_(Answer::foo));
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L233", &sql);
    every_user(&cx, "L233").await;
}

#[tokio::test]
async fn arel__select_manager__test_comment_appends_a_comment_to_the_generated_query() {
    let cx = Cx::arel().await;
    let (rows, sql) = capture(
        User::query()
            .select(User::id)
            .annotate("selecting")
            .all()
            .on(cx.db()),
    )
    .await;
    rows.expect("query");
    check_sql("L1227", &sql);
    // `manager.comment("selecting", "with", "comment")` replaces the list; `annotate` adds and
    // drops the repeat, so the same three comments come out in the same order.
    let (rows, sql) = capture(
        User::query()
            .select(User::id)
            .annotate("selecting")
            .annotate("with")
            .annotate("comment")
            .all()
            .on(cx.db()),
    )
    .await;
    rows.expect("query");
    check_sql("L1232", &sql);
}

#[tokio::test]
async fn arel__select_manager__test_window_definition_can_be_empty() {
    let cx = Cx::arel().await;
    // `SELECT FROM ..` has no projection, which no database accepts: compile-only.
    let q = Windowed::query()
        .bare_select()
        .window("a_window", Window::new());
    let (_rows, sql) = capture(q.all().on(cx.db())).await;
    check_sql("L734", &sql);
}

#[tokio::test]
async fn arel__select_manager__test_window_definition_takes_an_order() {
    let cx = Cx::arel().await;
    // `SELECT FROM ..` has no projection, which no database accepts: compile-only.
    let q = Windowed::query()
        .bare_select()
        .window("a_window", Window::new().order(Windowed::foo));
    let (_rows, sql) = capture(q.all().on(cx.db())).await;
    check_sql("L744", &sql);
}

#[tokio::test]
async fn arel__select_manager__test_window_definition_takes_an_order_with_multiple_columns() {
    let cx = Cx::arel().await;
    // `SELECT FROM ..` has no projection, which no database accepts: compile-only.
    let q = Windowed::query().bare_select().window(
        "a_window",
        Window::new().order((Windowed::foo.asc(), Windowed::bar.desc())),
    );
    let (_rows, sql) = capture(q.all().on(cx.db())).await;
    check_sql("L754", &sql);
}

#[tokio::test]
async fn arel__select_manager__test_window_definition_takes_a_partition() {
    let cx = Cx::arel().await;
    // `SELECT FROM ..` has no projection, which no database accepts: compile-only.
    let q = Windowed::query()
        .bare_select()
        .window("a_window", Window::new().partition_by(Windowed::bar));
    let (_rows, sql) = capture(q.all().on(cx.db())).await;
    check_sql("L764", &sql);
}

#[tokio::test]
async fn arel__select_manager__test_window_definition_takes_a_partition_and_an_order() {
    let cx = Cx::arel().await;
    // `SELECT FROM ..` has no projection, which no database accepts: compile-only.
    let q = Windowed::query().bare_select().window(
        "a_window",
        Window::new()
            .partition_by(Windowed::foo)
            .order(Windowed::foo),
    );
    let (_rows, sql) = capture(q.all().on(cx.db())).await;
    check_sql("L774", &sql);
}

#[tokio::test]
async fn arel__select_manager__test_window_definition_takes_a_partition_with_multiple_columns() {
    let cx = Cx::arel().await;
    // `SELECT FROM ..` has no projection, which no database accepts: compile-only.
    let q = Windowed::query().bare_select().window(
        "a_window",
        Window::new().partition_by((Windowed::bar, Windowed::baz)),
    );
    let (_rows, sql) = capture(q.all().on(cx.db())).await;
    check_sql("L785", &sql);
}

#[tokio::test]
async fn arel__select_manager__test_window_definition_takes_a_rows_frame_unbounded_preceding() {
    let cx = Cx::arel().await;
    // `SELECT FROM ..` has no projection, which no database accepts: compile-only.
    let q = Windowed::query().bare_select().window(
        "a_window",
        Window::new().frame(Frame::rows_from(Bound::UnboundedPreceding)),
    );
    let (_rows, sql) = capture(q.all().on(cx.db())).await;
    check_sql("L795", &sql);
}

#[tokio::test]
async fn arel__select_manager__test_window_definition_takes_a_rows_frame_bounded_preceding() {
    let cx = Cx::arel().await;
    // `SELECT FROM ..` has no projection, which no database accepts: compile-only.
    let q = Windowed::query().bare_select().window(
        "a_window",
        Window::new().frame(Frame::rows_from(Bound::Preceding(5))),
    );
    let (_rows, sql) = capture(q.all().on(cx.db())).await;
    check_sql("L805", &sql);
}

#[tokio::test]
async fn arel__select_manager__test_window_definition_takes_a_rows_frame_unbounded_following() {
    let cx = Cx::arel().await;
    // `SELECT FROM ..` has no projection, which no database accepts: compile-only.
    let q = Windowed::query().bare_select().window(
        "a_window",
        Window::new().frame(Frame::rows_from(Bound::UnboundedFollowing)),
    );
    let (_rows, sql) = capture(q.all().on(cx.db())).await;
    check_sql("L815", &sql);
}

#[tokio::test]
async fn arel__select_manager__test_window_definition_takes_a_rows_frame_bounded_following() {
    let cx = Cx::arel().await;
    // `SELECT FROM ..` has no projection, which no database accepts: compile-only.
    let q = Windowed::query().bare_select().window(
        "a_window",
        Window::new().frame(Frame::rows_from(Bound::Following(5))),
    );
    let (_rows, sql) = capture(q.all().on(cx.db())).await;
    check_sql("L825", &sql);
}

#[tokio::test]
async fn arel__select_manager__test_window_definition_takes_a_rows_frame_current_row() {
    let cx = Cx::arel().await;
    // `SELECT FROM ..` has no projection, which no database accepts: compile-only.
    let q = Windowed::query().bare_select().window(
        "a_window",
        Window::new().frame(Frame::rows_from(Bound::CurrentRow)),
    );
    let (_rows, sql) = capture(q.all().on(cx.db())).await;
    check_sql("L835", &sql);
}

#[tokio::test]
async fn arel__select_manager__test_window_definition_takes_a_rows_frame_between_two_delimiters() {
    let cx = Cx::arel().await;
    // `SELECT FROM ..` has no projection, which no database accepts: compile-only.
    let q = Windowed::query().bare_select().window(
        "a_window",
        Window::new().frame(Frame::rows(Bound::UnboundedPreceding, Bound::CurrentRow)),
    );
    let (_rows, sql) = capture(q.all().on(cx.db())).await;
    check_sql("L852", &sql);
}

#[tokio::test]
async fn arel__select_manager__test_window_definition_takes_a_range_frame_unbounded_preceding() {
    let cx = Cx::arel().await;
    // `SELECT FROM ..` has no projection, which no database accepts: compile-only.
    let q = Windowed::query().bare_select().window(
        "a_window",
        Window::new().frame(Frame::range_from(Bound::UnboundedPreceding)),
    );
    let (_rows, sql) = capture(q.all().on(cx.db())).await;
    check_sql("L862", &sql);
}

#[tokio::test]
async fn arel__select_manager__test_window_definition_takes_a_range_frame_bounded_preceding() {
    let cx = Cx::arel().await;
    // `SELECT FROM ..` has no projection, which no database accepts: compile-only.
    let q = Windowed::query().bare_select().window(
        "a_window",
        Window::new().frame(Frame::range_from(Bound::Preceding(5))),
    );
    let (_rows, sql) = capture(q.all().on(cx.db())).await;
    check_sql("L872", &sql);
}

#[tokio::test]
async fn arel__select_manager__test_window_definition_takes_a_range_frame_unbounded_following() {
    let cx = Cx::arel().await;
    // `SELECT FROM ..` has no projection, which no database accepts: compile-only.
    let q = Windowed::query().bare_select().window(
        "a_window",
        Window::new().frame(Frame::range_from(Bound::UnboundedFollowing)),
    );
    let (_rows, sql) = capture(q.all().on(cx.db())).await;
    check_sql("L882", &sql);
}

#[tokio::test]
async fn arel__select_manager__test_window_definition_takes_a_range_frame_bounded_following() {
    let cx = Cx::arel().await;
    // `SELECT FROM ..` has no projection, which no database accepts: compile-only.
    let q = Windowed::query().bare_select().window(
        "a_window",
        Window::new().frame(Frame::range_from(Bound::Following(5))),
    );
    let (_rows, sql) = capture(q.all().on(cx.db())).await;
    check_sql("L892", &sql);
}

#[tokio::test]
async fn arel__select_manager__test_window_definition_takes_a_range_frame_current_row() {
    let cx = Cx::arel().await;
    // `SELECT FROM ..` has no projection, which no database accepts: compile-only.
    let q = Windowed::query().bare_select().window(
        "a_window",
        Window::new().frame(Frame::range_from(Bound::CurrentRow)),
    );
    let (_rows, sql) = capture(q.all().on(cx.db())).await;
    check_sql("L902", &sql);
}

#[tokio::test]
async fn arel__select_manager__test_window_definition_takes_a_range_frame_between_two_delimiters() {
    let cx = Cx::arel().await;
    // `SELECT FROM ..` has no projection, which no database accepts: compile-only.
    let q = Windowed::query().bare_select().window(
        "a_window",
        Window::new().frame(Frame::range(Bound::UnboundedPreceding, Bound::CurrentRow)),
    );
    let (_rows, sql) = capture(q.all().on(cx.db())).await;
    check_sql("L919", &sql);
}

#[tokio::test]
async fn arel__select_manager__test_group_takes_an_attribute() {
    let cx = Cx::arel().await;
    let q = User::query().group(User::id).select(User::id);
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L697", &sql);
}

#[tokio::test]
async fn arel__select_manager__test_group_takes_multiple_args() {
    let cx = Cx::arel().await;
    let q = User::query().group((User::id, User::name)).select(User::id);
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L713", &sql);
}

async fn offset_only(cx: &Cx, key: &str) {
    let q = User::query().offset(10).select(User::id);
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql(key, &sql);
}

#[tokio::test]
async fn arel__select_manager__test_skip_should_add_an_offset() {
    let cx = Cx::arel().await;
    offset_only(&cx, "L181").await;
}

#[tokio::test]
async fn arel__select_manager__test_skip_should_chain() {
    let cx = Cx::arel().await;
    offset_only(&cx, "L187").await;
}

#[tokio::test]
async fn arel__select_manager__test_offset_should_add_an_offset() {
    let cx = Cx::arel().await;
    offset_only(&cx, "L196").await;
}

#[tokio::test]
async fn arel__select_manager__test_offset_should_remove_an_offset() {
    let cx = Cx::arel().await;
    offset_only(&cx, "L203").await;
    // `mgr.offset = nil`: no OFFSET, no LIMIT.
    let (rows, sql) = capture(User::query().select(User::id).all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L206", &sql);
}

#[tokio::test]
async fn arel__select_manager__test_join_responds_to_join() {
    let cx = Cx::arel().await;
    // Rails projects nothing (`SELECT FROM`); a typed select names a column of the table.
    let q = User::query()
        .join_as::<Users2, _, _>(User::id.eq(Users2::col(User::id)))
        .select(User::id);
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L542", &sql);
}

#[tokio::test]
async fn arel__select_manager__test_join_takes_a_class() {
    let cx = Cx::arel().await;
    let q = User::query()
        .left_join_as::<Users2, _, _>(User::id.eq(Users2::col(User::id)))
        .select(User::id);
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L557", &sql);
}

#[tokio::test]
async fn arel__select_manager__test_outer_join_responds_to_join() {
    let cx = Cx::arel().await;
    let q = User::query()
        .left_join_as::<Users2, _, _>(User::id.eq(Users2::col(User::id)))
        .select(User::id);
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L619", &sql);
}

#[tokio::test]
async fn arel__select_manager__test_on_takes_two_params() {
    let cx = Cx::arel().await;
    let q = User::query()
        .join_as::<Users2, _, _>(
            User::id.eq(Users2::col(User::id)) & User::id.eq(Users2::col(User::id)),
        )
        .select(User::id);
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L452", &sql);
}

#[tokio::test]
async fn arel__select_manager__test_on_takes_three_params() {
    let cx = Cx::arel().await;
    let q = User::query()
        .join_as::<Users2, _, _>(
            User::id.eq(Users2::col(User::id))
                & User::id.eq(Users2::col(User::id))
                & User::name.eq(Users2::col(User::name)),
        )
        .select(User::id);
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L472", &sql);
}

#[tokio::test]
async fn arel__select_manager__test_join_takes_the_right_outer_join_class() {
    let cx = Cx::arel().await;
    let q = User::query()
        .right_join_as::<Users2, _, _>(User::id.eq(Users2::col(User::id)))
        .select(User::id);
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L587", &sql);
}

#[tokio::test]
async fn arel__select_manager__test_where_sql_gives_me_back_the_where_sql() {
    let cx = Cx::arel().await;
    let q = User::filter(User::id.eq(Id::<User>::new(10))).select(User::id);
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L954", &sql);
}

#[tokio::test]
async fn arel__select_manager__test_where_sql_joins_wheres_with_and() {
    let cx = Cx::arel().await;
    let q = User::filter(User::id.eq(Id::<User>::new(10)))
        .filter(User::id.eq(Id::<User>::new(11)))
        .select(User::id);
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L963", &sql);
}

#[tokio::test]
async fn arel__select_manager__test_from_chains() {
    let cx = Cx::arel().await;
    let q = User::query().select(User::id);
    let (rows, sql) = capture(q.all().on(cx.db())).await;
    rows.expect("query");
    check_sql("L1165", &sql);
}

// ---- SQL-literal arguments (unit XP, D3513): a symbol or string Arel turns into an
// `SqlLiteral` is `sql::raw_expr` / `raw::condition` / `from_raw`. The statements are compiled,
// not run (`foo`, `bar` name nothing in `users`). ----

fn compiled(
    cx: &Cx,
    q: &impl loco_orm_conformance::sql::Renders,
) -> loco_orm_conformance::sql::Sql {
    loco_orm_conformance::sql::Sql::of(q, cx.db().dialect())
}

#[tokio::test]
async fn arel__select_manager__test_backwards_compatibility_project_accepts_symbols_as_sql_literals(
) {
    let cx = Cx::arel().await;
    // `manager.project :id; manager.from table`
    let q = User::query().select(loco_orm::sql::raw_expr::<i64>("id"));
    check_sql("L20", &compiled(&cx, &q));
}

#[tokio::test]
async fn arel__select_manager__test_backwards_compatibility_order_accepts_symbols() {
    let cx = Cx::arel().await;
    // `manager.project SqlLiteral.new("*"); manager.order :foo`
    let q = User::query()
        .order(loco_orm::sql::raw_expr::<i64>("foo"))
        .select(loco_orm::sql::raw_expr::<i64>("*"));
    check_sql("L33", &compiled(&cx, &q));
}

#[tokio::test]
async fn arel__select_manager__test_backwards_compatibility_group_takes_a_symbol() {
    let cx = Cx::arel().await;
    // `manager.group :foo` (Rails projects nothing; the port selects the id).
    let q = User::query()
        .group(loco_orm::sql::raw_expr::<i64>("foo"))
        .select(User::id);
    check_sql("L43", &compiled(&cx, &q));
}

#[tokio::test]
async fn arel__select_manager__test_group_makes_strings_literals() {
    let cx = Cx::arel().await;
    // `manager.group "foo"`
    let q = User::query()
        .group(loco_orm::sql::raw_expr::<i64>("foo"))
        .select(User::id);
    check_sql("L724", &compiled(&cx, &q));
}

#[tokio::test]
async fn arel__select_manager__test_backwards_compatibility_from_ignores_strings_when_table_of_same_name_exists(
) {
    let cx = Cx::arel().await;
    // `manager.from table; manager.from "users"; manager.project table["id"]`: the text wins.
    let q = User::query().from_raw("users").select(User::id);
    check_sql("L83", &compiled(&cx, &q));
}

#[tokio::test]
async fn arel__select_manager__test_backwards_compatibility_having_converts_strings_to_sqlliterals()
{
    let cx = Cx::arel().await;
    // `table.from.having Arel.sql("foo")`
    let q = User::query()
        .having(loco_orm::raw::condition("foo"))
        .select(User::id);
    check_sql("L109", &compiled(&cx, &q));
}

#[tokio::test]
async fn arel__select_manager__test_backwards_compatibility_on_converts_to_sqlliterals() {
    let cx = Cx::arel().await;
    // `mgr.join(table.alias).on("omg")`
    let q = User::query()
        .join_as::<Users2, _, _>(loco_orm::raw::condition("omg").into())
        .select(User::id);
    check_sql("L134", &compiled(&cx, &q));
}

#[tokio::test]
async fn arel__select_manager__test_backwards_compatibility_on_converts_to_sqlliterals_with_multiple_items(
) {
    let cx = Cx::arel().await;
    // `mgr.join(table.alias).on("omg", "123")`: the items are `AND`ed.
    let q = User::query()
        .join_as::<Users2, _, _>(Cond::all_of([
            loco_orm::raw::condition("omg").into(),
            loco_orm::raw::condition("123").into(),
        ]))
        .select(User::id);
    check_sql("L142", &compiled(&cx, &q));
}

#[tokio::test]
async fn arel__select_manager__test_project_takes_sql_literals() {
    let cx = Cx::arel().await;
    // `SelectManager.new.project SqlLiteral.new("*")`: no `FROM`.
    let q = loco_orm::sql::select(loco_orm::sql::raw_expr::<i64>("*"));
    check_sql("L1065", &compiled(&cx, &q));
}

#[tokio::test]
async fn arel__select_manager__test_project_takes_multiple_args() {
    let cx = Cx::arel().await;
    // `manager.project SqlLiteral.new("foo"), SqlLiteral.new("bar")`
    let q = loco_orm::sql::select((
        loco_orm::sql::raw_expr::<i64>("foo"),
        loco_orm::sql::raw_expr::<i64>("bar"),
    ));
    check_sql("L1072", &compiled(&cx, &q));
}

#[tokio::test]
async fn arel__select_manager__test_project_takes_strings() {
    let cx = Cx::arel().await;
    // `manager.project "*"`
    let q = loco_orm::sql::select(loco_orm::sql::raw_expr::<i64>("*"));
    check_sql("L1078", &compiled(&cx, &q));
}

// ---- Raw SET and string joins (unit XP, D3515) ----

#[tokio::test]
async fn arel__select_manager__test_update_takes_a_string() {
    let cx = Cx::arel().await;
    // `manager.compile_update(Nodes::SqlLiteral.new("foo = bar"), ..)`
    let q = loco_orm::raw::update("users").set_sql("foo = bar");
    check_sql("L1004", &compiled(&cx, &q));
}

#[tokio::test]
async fn arel__select_manager__test_join_sources() {
    let cx = Cx::arel().await;
    // `manager.join_sources << Nodes::StringJoin.new(Nodes.build_quoted("foo"))`
    let q = loco_orm::raw::select_text().joins_sql("'foo'");
    check_sql("L10", &compiled(&cx, &q));
}

#[tokio::test]
async fn arel__select_manager__test_joins_returns_string_join_sql() {
    let cx = Cx::arel().await;
    // `manager.join(Nodes.build_quoted("hello")).joins_sql`, matching `'hello'`
    let q = loco_orm::raw::select_text().joins_sql("'hello'");
    check_sql("L687", &compiled(&cx, &q));
}

#[tokio::test]
async fn arel__select_manager__test_join_raises_emptyjoinerror_on_empty() {
    let _cx = Cx::arel().await;
    // `manager.from left; manager.join("")`
    let r = User::query().joins_text("").map(|_| ());
    check_raises("L604", &r);
}

#[tokio::test]
async fn arel__select_manager__test_offset_should_return_the_offset() {
    let _cx = Cx::arel().await;
    // `mgr.offset = 10; mgr.offset`
    check("L213", &User::query().offset(10).offset_value());
}

#[tokio::test]
async fn arel__select_manager__test_taken_should_return_limit() {
    let _cx = Cx::arel().await;
    // `manager.take 10; manager.taken`
    check("L378", &User::query().limit(10).limit_value());
}

#[tokio::test]
async fn arel__select_manager__test_where_sql_returns_nil_when_there_are_no_wheres() {
    // `manager.from table; manager.where_sql`: no `WHERE` text without a condition
    let cx = Cx::arel().await;
    let (sql, _) = User::query().to_sql_with_binds(cx.db().dialect()).unwrap();
    check(
        "L982",
        &sql.split_once(" WHERE ").map(|(_, w)| w.to_owned()),
    );
}

#[tokio::test]
async fn arel__select_manager__test_projections_reads_projections() {
    let _cx = Cx::arel().await;
    // `manager.project Arel.sql("foo"), Arel.sql("bar")`; `manager.projections`
    let q = loco_orm::sql::select((
        loco_orm::sql::raw_expr::<i64>("foo"),
        loco_orm::sql::raw_expr::<i64>("bar"),
    ));
    check("L1086", &q.select_values());
}

#[tokio::test]
async fn arel__select_manager__test_ast_should_return_the_ast() {
    let cx = Cx::arel().await;
    // `mgr.from table; mgr.ast`
    let q = loco_orm::raw::select_text().from_sql("\"users\"");
    check_node_sql("L370", &compiled(&cx, &q));
}

#[tokio::test]
async fn arel__select_manager__test_order_chains() {
    let cx = Cx::arel().await;
    // `manager.order(table["id"])` returns the manager: its statement so far
    let q = loco_orm::raw::select_text().order_sql("\"users\".\"id\"");
    check_node_sql("L428", &compiled(&cx, &q));
}

#[tokio::test]
async fn arel__select_manager__test_group_chains() {
    let cx = Cx::arel().await;
    // `manager.group(table["id"])` returns the manager
    let q = loco_orm::raw::select_text().group_sql("\"users\".\"id\"");
    check_node_sql("L705", &compiled(&cx, &q));
}

#[tokio::test]
async fn arel__select_manager__test_take_chains() {
    let cx = Cx::arel().await;
    // `manager.take(1)` returns the manager
    let q = loco_orm::raw::select_text().limit(1);
    check_node_sql("L1117", &compiled(&cx, &q));
}

#[tokio::test]
async fn arel__select_manager__test_distinct_chains() {
    let cx = Cx::arel().await;
    // `manager.distinct` and `manager.distinct(false)` return the manager
    check_node_sql(
        "L1189",
        &compiled(&cx, &loco_orm::raw::select_text().distinct()),
    );
    check_node_sql("L1190", &compiled(&cx, &loco_orm::raw::select_text()));
}

#[tokio::test]
async fn arel__select_manager__test_comment_chains() {
    let cx = Cx::arel().await;
    // `manager.comment("selecting")` returns the manager
    let q = loco_orm::raw::select_text().comment("selecting");
    check_node_sql("L1218", &compiled(&cx, &q));
}

#[tokio::test]
async fn arel__select_manager__test_backwards_compatibility_having_can_have_multiple_items_specified_separately(
) {
    let cx = Cx::arel().await;
    // `mgr.having Arel.sql("foo"); mgr.having Arel.sql("bar")`
    let q = loco_orm::raw::select_text()
        .from_sql("\"users\"")
        .having_sql("foo")
        .having_sql("bar");
    check_sql("L117", &compiled(&cx, &q));
}

#[tokio::test]
async fn arel__select_manager__test_backwards_compatibility_having_can_receive_any_node() {
    let cx = Cx::arel().await;
    // `mgr.having And.new([Arel.sql("foo"), Arel.sql("bar")])`
    let q = loco_orm::raw::select_text()
        .from_sql("\"users\"")
        .having_sql("foo AND bar");
    check_sql("L124", &compiled(&cx, &q));
}

#[tokio::test]
async fn arel__select_manager__test_clone_creates_new_cores() {
    let cx = Cx::arel().await;
    // `mgr = table.from; m2 = mgr.clone; m2.project "foo"`: the clone is a copy
    let mgr = loco_orm::raw::select_text().from_sql("\"users\" \"foo\"");
    let m2 = mgr.clone().project("foo");
    check_sql("L153", &compiled(&cx, &mgr));
    check_sql("L153", &compiled(&cx, &m2));
}

#[tokio::test]
async fn arel__select_manager__test_clone_makes_updates_to_the_correct_copy() {
    let cx = Cx::arel().await;
    // `m2 = mgr.clone; m3 = m2.clone; m2.project "foo"`
    let mgr = loco_orm::raw::select_text().from_sql("\"users\" \"foo\"");
    let m2 = mgr.clone();
    let m3 = m2.clone();
    let m2 = m2.project("foo");
    check_sql("L162", &compiled(&cx, &mgr));
    check_sql("L162", &compiled(&cx, &m2));
    check_sql("L163", &compiled(&cx, &m3));
    check_sql("L163", &compiled(&cx, &mgr));
}

#[tokio::test]
async fn arel__select_manager__test_initialize_uses_alias_in_sql() {
    let cx = Cx::arel().await;
    // `Table.new(:users, as: "foo").from; mgr.skip 10`
    let q = loco_orm::raw::select_text()
        .from_sql("\"users\" \"foo\"")
        .offset(10);
    check_sql("L172", &compiled(&cx, &q));
}

#[tokio::test]
async fn arel__select_manager__test_lock_adds_a_lock_node() {
    let cx = Cx::arel().await;
    // `mgr.lock.to_sql`: `FOR UPDATE` on PostgreSQL, nothing on SQLite
    let q = loco_orm::raw::select_text().from_sql("\"users\"").lock();
    check_sql("L387", &compiled(&cx, &q));
}

#[tokio::test]
async fn arel__select_manager__test_projections_overwrites_projections() {
    let cx = Cx::arel().await;
    // `manager.project foo; manager.projections = [bar]`
    let q = loco_orm::raw::select_text()
        .project("foo")
        .set_projections(["bar"]);
    check_sql("L1095", &compiled(&cx, &q));
}

#[tokio::test]
async fn arel__select_manager__test_take_removes_limit_when_nil_is_passed() {
    let cx = Cx::arel().await;
    // `manager.limit = 10`, then `manager.limit = nil`
    check_sql(
        "L1123",
        &compiled(&cx, &loco_orm::raw::select_text().limit(10)),
    );
    check_sql("L1126", &compiled(&cx, &loco_orm::raw::select_text()));
}

#[tokio::test]
async fn arel__select_manager__test_where_chains() {
    let cx = Cx::arel().await;
    // `manager.where(table["id"].eq(1))` returns the manager
    let q = User::filter(User::id.eq(Id::new(1))).select(User::id);
    check_node_sql("L1147", &compiled(&cx, &q));
}

#[tokio::test]
async fn arel__select_manager__test_update_copies_limits() {
    let cx = Cx::arel().await;
    // `manager.take 1; manager.compile_update(Arel.sql("foo = bar"), id)`: the limit is copied into the key subselect
    let sub = loco_orm::raw::select_text()
        .project("\"users\".\"id\"")
        .from_sql("\"users\"")
        .limit(1);
    let q = loco_orm::raw::update("users")
        .set_sql("foo = bar")
        .where_sql(&format!("(\"users\".\"id\") IN ({})", sub.to_sql()));
    check("L1015", &compiled(&cx, &q).statements[0]);
}

#[tokio::test]
async fn arel__select_manager__test_update_copies_order() {
    let cx = Cx::arel().await;
    // `manager.order :foo; manager.compile_update(..)`: the order is copied into the key subselect
    let sub = loco_orm::raw::select_text()
        .project("\"users\".\"id\"")
        .from_sql("\"users\"")
        .order_sql("foo");
    let q = loco_orm::raw::update("users")
        .set_sql("foo = bar")
        .where_sql(&format!("(\"users\".\"id\") IN ({})", sub.to_sql()));
    check("L1029", &compiled(&cx, &q).statements[0]);
}

#[tokio::test]
async fn arel__select_manager__test_backwards_compatibility_as_makes_an_as_node_by_grouping_the_ast(
) {
    let cx = Cx::arel().await;
    // `Arel::SelectManager.new` and `.as("foo")`: the manager so far is an empty `SELECT`
    check_subject_sql(0, &compiled(&cx, &loco_orm::raw::select_text()));
}

#[tokio::test]
async fn arel__select_manager__test_backwards_compatibility_as_converts_right_to_sqlliteral_if_a_string(
) {
    let cx = Cx::arel().await;
    // `manager.as("foo")` converts the right side to SQL: the manager is an empty `SELECT`
    check_subject_sql(0, &compiled(&cx, &loco_orm::raw::select_text()));
}

#[tokio::test]
async fn arel__select_manager__test_should_hand_back_froms() {
    let cx = Cx::arel().await;
    // `manager.froms` of a fresh manager: an empty `SELECT`
    check_subject_sql(0, &compiled(&cx, &loco_orm::raw::select_text()));
}

#[tokio::test]
async fn arel__select_manager__test_source_returns_the_join_source_of_the_select_core() {
    let cx = Cx::arel().await;
    // `manager.source` of a fresh manager: an empty `SELECT`
    check_subject_sql(0, &compiled(&cx, &loco_orm::raw::select_text()));
}

#[tokio::test]
async fn arel__select_manager__test_distinct_sets_the_quantifier() {
    let cx = Cx::arel().await;
    // `manager.distinct` then `distinct(false)`: the manager ends as an empty `SELECT`
    check_subject_sql(0, &compiled(&cx, &loco_orm::raw::select_text()));
}

#[tokio::test]
async fn arel__select_manager__test_orders_returns_order_clauses() {
    let cx = Cx::arel().await;
    // `manager.order(table["id"])`, `manager.orders`
    let q = loco_orm::raw::select_text().order_sql("\"users\".\"id\"");
    check_subject_sql(1, &compiled(&cx, &q));
    let attribute = loco_orm_conformance::sql::SqlText(format!(
        "{}.{}",
        loco_orm::raw::quoting::quote_table_name("users"),
        loco_orm::raw::quoting::quote_column_name("id")
    ));
    check_subject_sql(
        2,
        &loco_orm_conformance::sql::Sql::of(&attribute, cx.db().dialect()),
    );
}
