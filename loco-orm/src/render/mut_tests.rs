//! Tests written to kill the mutants cargo-mutants left alive in `render/{mod,dml}.rs` (D959).

use super::*;
use crate::ast::plain_join;
use crate::ast::Node;
use crate::ast::{
    BinOp, ConflictAction, ConflictAst, InsertAst, JoinAst, OrderAst, UpdateAst, UpdateFromAst,
    UPDATE_ALIAS,
};
use crate::render::dialect::{Postgres, SqlDialect, Sqlite};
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
        bare: false,
    }];
    ast
}

#[test]
fn limited_ids_postgres_aliases_order_then_key() {
    let (st, at) = limited_ids(&ordered(), col("posts", "id"), Dialect::Postgres).unwrap();
    assert_eq!(at, 1);
    let sql: String = st.sql.into();
    assert!(
        sql.starts_with(r#"SELECT DISTINCT "posts"."title" AS "alias_0", "posts"."id" FROM"#),
        "{sql}"
    );
}

#[test]
fn limited_ids_sqlite_selects_the_key_alone() {
    let (st, at) = limited_ids(&ordered(), col("posts", "id"), Dialect::Sqlite).unwrap();
    assert_eq!(at, 0);
    let sql: String = st.sql.into();
    assert!(
        sql.starts_with(r#"SELECT DISTINCT "posts"."id" FROM"#),
        "{sql}"
    );
    assert!(!sql.contains("alias_0"), "{sql}");
}

fn with_comments_join() -> SelectAst {
    let mut ast = ordered();
    ast.joins.push(crate::ast::JoinAst {
        left: true,
        full: false,
        right: false,
        table: "comments",
        alias: None,
        source: None,
        lateral: false,
        assoc: Some("comments"),
        on: eq(col("comments", "post_id"), col("posts", "id")),
    });
    ast
}

#[test]
fn limited_ids_drops_a_child_join_nothing_reads() {
    let (st, _) = limited_ids(&with_comments_join(), col("posts", "id"), Dialect::Sqlite).unwrap();
    let sql: String = st.sql.into();
    assert!(!sql.contains("JOIN"), "{sql}");
}

#[test]
fn limited_ids_keeps_a_child_join_a_condition_reads() {
    for read in ["where", "order"] {
        let mut ast = with_comments_join();
        if read == "where" {
            ast.filter = Some(eq(col("comments", "id"), int(1)));
        } else {
            ast.order[0].expr = col("comments", "id");
        }
        let (st, _) = limited_ids(&ast, col("posts", "id"), Dialect::Sqlite).unwrap();
        let sql: String = st.sql.into();
        assert!(
            sql.contains(r#"LEFT OUTER JOIN "comments""#),
            "{read}: {sql}"
        );
    }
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
        left,
        alias: Some("u"),
        ..plain_join("users", eq(col("u", "id"), col("posts", "user_id")))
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
            r#"UPDATE "posts" AS "{a}" SET "title" = ? FROM "posts" LEFT OUTER JOIN "users" AS "u" ON "u"."id" = "posts"."user_id" WHERE "posts"."id" = ?"#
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
    assert_eq!(
        over.binds.len(),
        1,
        "the IN list is inlined; the SET bind stays"
    );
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
    assert_eq!(
        text(none),
        r#"INSERT INTO "posts" ("a", "b") RETURNING "id""#
    );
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
        insert_owned(narrow(D::BIND_LIMIT), dialect)
            .unwrap()
            .binds
            .len(),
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
        s.joins
            .push(plain_join("b", eq(col("a", "id"), col("b", "a_id"))));
    }
    if filter {
        s.filter = Some(eq(col("a", "x"), int(1)));
    }
    s
}

#[test]
fn insert_select_ignore_ends_a_sqlite_join_with_where_1() {
    let run = |j, f, d| text(insert_select_ignore("t", &["x", "y"], &source(j, f), d).unwrap());
    assert!(run(true, false, Dialect::Sqlite).ends_with(" WHERE 1 ON CONFLICT DO NOTHING"));
    assert!(!run(true, true, Dialect::Sqlite).contains("WHERE 1 "));
    assert!(!run(false, false, Dialect::Sqlite).contains("WHERE 1"));
    assert!(!run(true, false, Dialect::Postgres).contains("WHERE 1"));
    assert!(run(false, false, Dialect::Postgres).ends_with(" ON CONFLICT DO NOTHING"));
    let plain =
        text(insert_select("t", &["x", "y"], &source(true, false), Dialect::Sqlite).unwrap());
    assert!(
        !plain.contains("WHERE 1") && !plain.contains("CONFLICT"),
        "{plain}"
    );
}

#[test]
fn insert_select_checks_the_width() {
    for d in [Dialect::Postgres, Dialect::Sqlite] {
        assert!(insert_select("t", &["x"], &source(false, false), d).is_err());
        assert!(insert_select("t", &["x", "y"], &source(false, false), d).is_ok());
    }
}

// ---- `inline_binds`, `distinct_column`, `strip_direction`, `dollar_number` ----

fn text_bind(s: &str) -> Bind {
    Bind::Text(s.to_owned())
}

#[test]
fn inline_binds_sqlite_replaces_question_marks_in_order() {
    let sql = inline_binds(
        "a = ? AND b = ?",
        &[Bind::I64(1), text_bind("x")],
        Dialect::Sqlite,
    )
    .unwrap();
    assert_eq!(sql, "a = 1 AND b = 'x'");
}

#[test]
fn inline_binds_skips_placeholders_inside_quotes() {
    let binds = [Bind::I64(7)];
    for d in [Dialect::Sqlite, Dialect::Postgres] {
        let q = if d == Dialect::Sqlite { "?" } else { "$1" };
        let sql = format!("x = '{q} ?' AND y = \"{q} $1\" AND z = {q}");
        let want = "x = '".to_owned() + q + " ?' AND y = \"" + q + " $1\" AND z = 7";
        assert_eq!(inline_binds(&sql, &binds, d).unwrap(), want, "{d:?}");
    }
    // A quote closes only on its own kind: `"` inside `'..'` stays text, and the text after it is
    // still quoted.
    assert_eq!(
        inline_binds("'a\"?' ?", &[Bind::I64(2)], Dialect::Sqlite).unwrap(),
        "'a\"?' 2"
    );
    assert_eq!(
        inline_binds("\"a'?\" ?", &[Bind::I64(2)], Dialect::Sqlite).unwrap(),
        "\"a'?\" 2"
    );
}

#[test]
fn inline_binds_dialect_branches() {
    // `?` is only a placeholder on SQLite, `$n` only off SQLite.
    assert_eq!(
        inline_binds("a ? $1", &[Bind::I64(5)], Dialect::Postgres).unwrap(),
        "a ? 5"
    );
    assert_eq!(
        inline_binds("a ? $1", &[Bind::I64(5)], Dialect::Sqlite).unwrap(),
        "a 5 $1"
    );
    // A `$` with no digit after it is plain text.
    assert_eq!(
        inline_binds("a $x $", &[], Dialect::Postgres).unwrap(),
        "a $x $"
    );
}

#[test]
fn inline_binds_reads_multi_digit_and_out_of_order_numbers() {
    let binds: Vec<Bind> = (1..=12).map(Bind::I64).collect();
    assert_eq!(
        inline_binds("$12 $10 $2 $1$3", &binds, Dialect::Postgres).unwrap(),
        "12 10 2 13"
    );
    assert_eq!(
        inline_binds("$11,$1", &binds, Dialect::Postgres).unwrap(),
        "11,1"
    );
}

#[test]
fn inline_binds_past_the_end_is_an_error() {
    assert!(inline_binds("?", &[], Dialect::Sqlite).is_err());
    assert!(inline_binds("? ?", &[Bind::I64(1)], Dialect::Sqlite).is_err());
    assert!(inline_binds("$1", &[], Dialect::Postgres).is_err());
    assert!(inline_binds("$0", &[Bind::I64(1)], Dialect::Postgres).is_err());
    assert!(inline_binds("$2", &[Bind::I64(1)], Dialect::Postgres).is_err());
}

#[test]
fn dollar_number_reads_exactly_the_digits() {
    let mut chars = "123abc".chars().peekable();
    assert_eq!(dollar_number(&mut chars), 123);
    assert_eq!(chars.collect::<String>(), "abc");
    let mut chars = "07".chars().peekable();
    assert_eq!(dollar_number(&mut chars), 7);
    let mut chars = "x".chars().peekable();
    assert_eq!(dollar_number(&mut chars), 0);
    assert_eq!(chars.next(), Some('x'));
}

fn fragment(text: &str, bare: bool) -> OrderAst {
    OrderAst {
        expr: Node::Fragment {
            text: text.to_owned(),
            binds: vec![Bind::I64(9)],
            retryable: true,
        },
        desc: false,
        nulls: None,
        bare,
    }
}

#[test]
fn distinct_column_strips_only_a_bare_fragment() {
    let Node::Fragment {
        text,
        binds,
        retryable,
    } = distinct_column(&fragment("title DESC", true))
    else {
        panic!("a fragment stays a fragment");
    };
    assert_eq!(text, "title");
    assert_eq!(binds, vec![Bind::I64(9)]);
    assert!(retryable);
    // Not bare: kept as written.
    assert_eq!(
        distinct_column(&fragment("title DESC", false)),
        fragment("title DESC", false).expr
    );
    // A bare term that is not a fragment is kept too.
    let column = OrderAst {
        expr: col("posts", "title"),
        desc: false,
        nulls: None,
        bare: true,
    };
    assert_eq!(distinct_column(&column), col("posts", "title"));
}

#[test]
fn strip_direction_removes_trailing_direction_and_nulls() {
    for (given, want) in [
        ("title", "title"),
        ("title ASC", "title"),
        ("title desc", "title"),
        ("title  DESC  ", "title"),
        ("title NULLS FIRST", "title"),
        ("title nulls last", "title"),
        ("title DESC NULLS LAST", "title"),
        ("title ASC NULLS FIRST", "title"),
        // The direction must be a whole word.
        ("basc", "basc"),
        ("desc", "desc"),
        ("posts.desc", "posts.desc"),
        ("title ASCII", "title ASCII"),
        // Only a trailing term, only once per kind.
        ("asc title", "asc title"),
        ("title ASC DESC", "title"),
        ("a DESC DESC DESC", "a DESC"),
        ("lower(t) DESC", "lower(t)"),
    ] {
        assert_eq!(strip_direction(given), want, "{given:?}");
    }
}
