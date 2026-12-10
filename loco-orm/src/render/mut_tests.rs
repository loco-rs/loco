//! Tests written to kill the mutants cargo-mutants left alive in `render/{mod,dml}.rs` (D959).

use super::*;
use crate::ast::Node;
use crate::ast::{
    BinOp, ConflictAction, ConflictAst, InsertAst, JoinAst, OrderAst, UpdateAst, UpdateFromAst,
    UPDATE_ALIAS,
};
use crate::render::dialect::{Postgres, Sqlite, SqlDialect};
use crate::types::Bind;

fn col(table: &'static str, column: &'static str) -> Node {
    Node::Column { table, column }
}

fn int(n: i64) -> Node {
    Node::Bind(Bind::I64(n))
}

fn eq(l: Node, r: Node) -> Node {
    Node::Binary(Box::new(l), BinOp::Eq, Box::new(r))
}

fn ordered() -> SelectAst {
    let mut ast = SelectAst::new("posts", vec![col("posts", "id")]);
    ast.order = vec![OrderAst {
        expr: col("posts", "title"),
        desc: false,
        nulls: None,
    }];
    ast
}

#[test]
fn limited_ids_postgres_aliases_order_then_key() {
    let (st, at) = limited_ids(&ordered(), col("posts", "id"), Dialect::Postgres).unwrap();
    assert_eq!(at, 1);
    let sql: String = st.sql.into();
    assert!(sql.starts_with(r#"SELECT DISTINCT "posts"."title" AS "alias_0", "posts"."id" FROM"#), "{sql}");
}

#[test]
fn limited_ids_sqlite_selects_the_key_alone() {
    let (st, at) = limited_ids(&ordered(), col("posts", "id"), Dialect::Sqlite).unwrap();
    assert_eq!(at, 0);
    let sql: String = st.sql.into();
    assert!(sql.starts_with(r#"SELECT DISTINCT "posts"."id" FROM"#), "{sql}");
    assert!(!sql.contains("alias_0"), "{sql}");
}

#[test]
fn select_inline_writes_the_literals() {
    let mut ast = SelectAst::new("posts", vec![col("posts", "id")]);
    ast.filter = Some(eq(col("posts", "id"), int(7)));
    for d in [Dialect::Postgres, Dialect::Sqlite] {
        assert_eq!(
            select_inline(&ast, d).unwrap(),
            r#"SELECT "posts"."id" FROM "posts" WHERE "posts"."id" = 7"#
        );
    }
}

fn update_from_ast(left: bool) -> UpdateFromAst {
    let mut select = SelectAst::new("posts", vec![]);
    select.joins.push(JoinAst {
        source: None,
        left,
        lateral: false,
        full: false,
        right: false,
        assoc: None,
        table: "users",
        alias: Some("u"),
        on: eq(col("u", "id"), col("posts", "user_id")),
    });
    select.filter = Some(eq(col("posts", "id"), int(1)));
    UpdateFromAst {
        table: "posts",
        sets: vec![("title", int(2))],
        select,
    }
}

#[test]
fn update_from_spells_aliases_per_dialect() {
    let a = UPDATE_ALIAS;
    let pg = update_from(&update_from_ast(false), Dialect::Postgres).unwrap();
    assert_eq!(
        String::from(pg.sql),
        format!(
            r#"UPDATE "posts" "{a}" SET "title" = $1 FROM "posts" INNER JOIN "users" "u" ON "u"."id" = "posts"."user_id" WHERE "posts"."id" = $2"#
        )
    );
    let lite = update_from(&update_from_ast(true), Dialect::Sqlite).unwrap();
    assert_eq!(
        String::from(lite.sql),
        format!(
            r#"UPDATE "posts" AS "{a}" SET "title" = ? FROM "posts" LEFT JOIN "users" AS "u" ON "u"."id" = "posts"."user_id" WHERE "posts"."id" = ?"#
        )
    );
}

fn update_with_list(n: usize) -> UpdateAst {
    UpdateAst {
        table: "posts",
        sets: vec![("title", int(0))],
        filter: Some(Node::In {
            expr: Box::new(col("posts", "id")),
            list: (0..n as i64).map(int).collect(),
            negated: false,
        }),
        returning: vec![],
    }
}

fn boundary<D: SqlDialect>(dialect: Dialect) {
    // The SET value is one bind, so `LIMIT - 1` list items make exactly `LIMIT` binds.
    let at = update(&update_with_list(D::BIND_LIMIT - 1), dialect).unwrap();
    assert_eq!(at.binds.len(), D::BIND_LIMIT);
    // One more crosses it: the statement is rendered with literals and keeps only the SET bind.
    let over = update(&update_with_list(D::BIND_LIMIT), dialect).unwrap();
    assert_eq!(over.binds.len(), 1, "the IN list is inlined; the SET bind stays");
}

#[test]
fn bind_limit_boundary_sqlite() {
    boundary::<Sqlite>(Dialect::Sqlite);
}

#[test]
fn bind_limit_boundary_postgres() {
    boundary::<Postgres>(Dialect::Postgres);
}

fn ins(rows: usize) -> InsertAst {
    InsertAst {
        table: "posts",
        columns: vec!["a", "b"],
        rows: (0..rows as i64)
            .map(|i| vec![Bind::I64(i), Bind::I64(i)])
            .collect(),
        conflict: None,
        returning: vec!["id"],
        returning_exprs: vec![],
    }
}

fn text(st: Statement) -> String {
    st.sql.into()
}

#[test]
fn insert_owned_writes_rows_and_returning() {
    assert_eq!(
        text(insert_owned(ins(2), Dialect::Postgres).unwrap()),
        r#"INSERT INTO "posts" ("a", "b") VALUES ($1, $2), ($3, $4) RETURNING "id""#
    );
    assert_eq!(
        text(insert_owned(ins(2), Dialect::Sqlite).unwrap()),
        r#"INSERT INTO "posts" ("a", "b") VALUES (?, ?), (?, ?) RETURNING "id""#
    );
    let none = insert_owned(ins(0), Dialect::Sqlite).unwrap();
    assert_eq!(text(none), r#"INSERT INTO "posts" ("a", "b") RETURNING "id""#);
}

#[test]
fn insert_owned_rejects_a_ragged_row() {
    for d in [Dialect::Postgres, Dialect::Sqlite] {
        let mut ast = ins(2);
        ast.rows[1].pop();
        assert!(insert_owned(ast, d).is_err());
        let mut ast = ins(2);
        ast.rows[0].push(Bind::I64(9));
        assert!(insert_owned(ast, d).is_err());
    }
}

fn owned_limit<D: SqlDialect>(dialect: Dialect) {
    let mut at = ins(D::BIND_LIMIT / 2);
    at.columns = vec!["a", "b"];
    assert_eq!(
        insert_owned(at, dialect).unwrap().binds.len(),
        D::BIND_LIMIT / 2 * 2
    );
    // One column wide: exactly LIMIT binds pass, one more is refused.
    let narrow = |n: usize| InsertAst {
        columns: vec!["a"],
        rows: (0..n as i64).map(|i| vec![Bind::I64(i)]).collect(),
        ..ins(0)
    };
    assert_eq!(
        insert_owned(narrow(D::BIND_LIMIT), dialect).unwrap().binds.len(),
        D::BIND_LIMIT
    );
    assert!(insert_owned(narrow(D::BIND_LIMIT + 1), dialect).is_err());
}

#[test]
fn insert_owned_bind_limit_sqlite() {
    owned_limit::<Sqlite>(Dialect::Sqlite);
}

#[test]
fn insert_owned_bind_limit_postgres() {
    owned_limit::<Postgres>(Dialect::Postgres);
}

#[test]
fn insert_owned_general_path_keeps_conflict_and_expression_returning() {
    for d in [Dialect::Postgres, Dialect::Sqlite] {
        let mut c = ins(1);
        c.conflict = Some(ConflictAst {
            target: vec![],
            target_exprs: vec![],
            target_where: None,
            action: ConflictAction::Nothing,
        });
        let want = text(insert(&c, d).unwrap());
        assert!(want.contains("ON CONFLICT"), "{want}");
        assert_eq!(text(insert_owned(c, d).unwrap()), want);

        let mut r = ins(1);
        r.returning_exprs = vec![col("posts", "a")];
        let want = text(insert(&r, d).unwrap());
        assert_eq!(text(insert_owned(r, d).unwrap()), want);

        let mut e = ins(1);
        e.columns.clear();
        e.rows = vec![vec![]];
        let want = text(insert(&e, d).unwrap());
        assert_eq!(text(insert_owned(e, d).unwrap()), want);
    }
}

fn source(join: bool, filter: bool) -> SelectAst {
    let mut s = SelectAst::new("a", vec![col("a", "x"), col("a", "y")]);
    if join {
        s.joins.push(JoinAst {
            source: None,
            left: false,
            lateral: false,
            full: false,
            right: false,
            assoc: None,
            table: "b",
            alias: None,
            on: eq(col("a", "id"), col("b", "a_id")),
        });
    }
    if filter {
        s.filter = Some(eq(col("a", "x"), int(1)));
    }
    s
}

#[test]
fn insert_select_ignore_ends_a_sqlite_join_with_where_1() {
    let run = |j, f, d| {
        text(insert_select_ignore("t", &["x", "y"], &source(j, f), d).unwrap())
    };
    assert!(run(true, false, Dialect::Sqlite).ends_with(" WHERE 1 ON CONFLICT DO NOTHING"));
    assert!(!run(true, true, Dialect::Sqlite).contains("WHERE 1 "));
    assert!(!run(false, false, Dialect::Sqlite).contains("WHERE 1"));
    assert!(!run(true, false, Dialect::Postgres).contains("WHERE 1"));
    assert!(run(false, false, Dialect::Postgres).ends_with(" ON CONFLICT DO NOTHING"));
    let plain = text(insert_select("t", &["x", "y"], &source(true, false), Dialect::Sqlite).unwrap());
    assert!(!plain.contains("WHERE 1") && !plain.contains("CONFLICT"), "{plain}");
}

#[test]
fn insert_select_checks_the_width() {
    for d in [Dialect::Postgres, Dialect::Sqlite] {
        assert!(insert_select("t", &["x"], &source(false, false), d).is_err());
        assert!(insert_select("t", &["x", "y"], &source(false, false), d).is_ok());
    }
}

// ---- select.rs (D959 continued) ----

#[test]
fn comment_text_strips_only_whitespace_after_the_markers() {
    use crate::render::select::comment_text;
    assert_eq!(comment_text("/*x*/"), "x");
    assert_eq!(comment_text("/*+x*/"), "x");
    assert_eq!(comment_text("/*ab*/"), "ab");
    assert_eq!(comment_text("/* a */"), "a");
    assert_eq!(comment_text("/*+ a */"), "a");
    assert_eq!(comment_text("/*  a  */"), " a ");
    assert_eq!(comment_text("a*/"), "a");
    assert_eq!(comment_text("a /*b*/ c"), "a / *b* / c");
}

fn wrapped(outer_table: &'static str, arm_cols: Vec<Node>) -> SelectAst {
    let cols = vec![col("t", "id")];
    let mut a = SelectAst::new("t", cols.clone());
    let mut b = SelectAst::new("t", arm_cols);
    b.table = "t";
    a.set_ops.push((crate::ast::SetOp::Union, b));
    let mut outer = SelectAst::new(outer_table, cols);
    outer.from = Some(Box::new(a));
    outer
}

#[test]
fn redundant_wrapper_needs_same_table_and_same_arm_columns() {
    use crate::render::select::redundant_wrapper_with;
    assert!(redundant_wrapper_with(&wrapped("t", vec![col("t", "id")]), false).is_some());
    assert!(redundant_wrapper_with(&wrapped("other", vec![col("t", "id")]), false).is_none());
    assert!(redundant_wrapper_with(&wrapped("t", vec![col("t", "name")]), false).is_none());
}

#[test]
fn select_hints_are_space_separated_and_distinct_blocks_bare() {
    let mut ast = SelectAst::new("posts", vec![col("posts", "id")]);
    ast.optimizer_hints = vec!["A", "B"];
    for d in [Dialect::Postgres, Dialect::Sqlite] {
        assert_eq!(
            text(select(&ast, d).unwrap()),
            r#"SELECT /*+ A B */ "posts"."id" FROM "posts""#
        );
    }
    let mut bare = SelectAst::new("posts", vec![]);
    bare.bare = true;
    assert!(text(select(&bare, Dialect::Postgres).unwrap()).starts_with("SELECT FROM"));
    bare.distinct = true;
    assert!(text(select(&bare, Dialect::Postgres).unwrap()).starts_with("SELECT DISTINCT "));
}

#[test]
fn select_from_sources_by_dialect() {
    let mut cte = SelectAst::new("posts", vec![col("posts", "id")]);
    cte.from_table = Some("recent");
    assert_eq!(
        text(select(&cte, Dialect::Postgres).unwrap()),
        r#"SELECT "posts"."id" FROM "recent" "posts""#
    );
    assert_eq!(
        text(select(&cte, Dialect::Sqlite).unwrap()),
        r#"SELECT "posts"."id" FROM "recent" AS "posts""#
    );
    let mut raw = SelectAst::new("posts", vec![col("posts", "id")]);
    raw.from_raw = Some("edges /*! USE INDEX(i) */");
    for d in [Dialect::Postgres, Dialect::Sqlite] {
        assert_eq!(
            text(select(&raw, d).unwrap()),
            r#"SELECT "posts"."id" FROM edges /*! USE INDEX(i) */"#
        );
    }
}

fn select_limit<D: SqlDialect>(dialect: Dialect) {
    let list = |n: usize| {
        let mut s = SelectAst::new("posts", vec![col("posts", "id")]);
        s.filter = Some(Node::In {
            expr: Box::new(col("posts", "id")),
            list: (0..n as i64).map(int).collect(),
            negated: false,
        });
        s
    };
    assert_eq!(select(&list(D::BIND_LIMIT), dialect).unwrap().binds.len(), D::BIND_LIMIT);
    assert!(select(&list(D::BIND_LIMIT + 1), dialect).unwrap().binds.is_empty());
}

#[test]
fn select_bind_limit_boundary_sqlite() {
    select_limit::<Sqlite>(Dialect::Sqlite);
}

#[test]
fn select_bind_limit_boundary_postgres() {
    select_limit::<Postgres>(Dialect::Postgres);
}
