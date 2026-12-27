//! `sanitize_test.rb` (unit HY, D242): `sanitize_sql_like` is `loco_orm::sanitize_like` with Rails' default `\\`.

use loco_orm::{sanitize_like, LikePattern};
use loco_orm_conformance::ar::assoc::Post;
use loco_orm_conformance::oracle::{check_holds, check_match, unchecked};
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn sanitize__test_sanitize_sql_like() {
    let _cx = Cx::new(&[]).await;
    // `Binary.sanitize_sql_like("100%")`.
    check("L74", &sanitize_like("100%", '\\'));
    check("L75", &sanitize_like("snake_cased_string", '\\'));
    check("L76", &sanitize_like("C:\\Programs\\MsPaint", '\\'));
    check("L77", &sanitize_like("normal string 42", '\\'));
}

/// `Class.new(Post)` with a class method and a scope. The term is a bind, not part of the text.
#[model(table_name = "posts")]
pub struct SearchablePost {
    pub id: Id<SearchablePost>,
    pub title: String,
}

impl SearchablePost {
    /// `where("title LIKE ?", sanitize_sql_like(term, "!"))`
    fn search_as_method(term: &str) -> Query<Self> {
        Self::filter(condition("title LIKE ?").bind(sanitize_like(term, '!')))
    }
}

#[scopes]
impl SearchablePost {
    #[scope]
    pub fn search_as_scope(q: Query<SearchablePost>, term: &str) -> Query<SearchablePost> {
        q.filter(condition("title LIKE ?").bind(sanitize_like(term, '!')))
    }
}

#[tokio::test]
async fn sanitize__test_sanitize_sql_like_example_use_case() {
    let cx = Cx::new(&["posts"]).await;
    let tx = cx.tx().await;
    let placeholder = match tx.dialect() {
        loco_orm::Dialect::Postgres => r"title LIKE \$1",
        _ => r"title LIKE \?",
    };
    let by_method = SearchablePost::search_as_method("20% _reduction_!").all();
    let (rows, sql) = capture(by_method.on(&tx)).await;
    rows.expect("query");
    check_match("L114", sql.only(), placeholder);
    let by_scope = SearchablePost::search_as_scope("20% _reduction_!").all();
    let (rows, sql) = capture(by_scope.on(&tx)).await;
    rows.expect("query");
    check_match("L118", sql.only(), placeholder);
}

// ---- `sanitize_sql_array` and the bind helpers (unit XP, D3501) ----------------------------
//
// `Binary.sanitize_sql_array([text, *values])` is `raw::condition(text).bind(..).sanitized(d)`;
// the test's private `bind(statement, *vars)` (Rails' `replace_bind_variables` /
// `replace_named_bind_variables`) is `.bound(d)`. Ruby's `"Bambi".mb_chars` is the same `&str`
// in Rust, so its deprecation assertions have nothing to check; the value assertions do.

use loco_orm::raw::{condition, RawCond};

/// Why the `assert_deprecated` around a `mb_chars` bind has no check here.
const MB_CHARS: &str =
    "`String#mb_chars` is deprecated in Rails; a Rust `&str` has no such wrapper to pass";

fn sanitized(cx: &Cx, cond: RawCond) -> loco_orm::Result<String> {
    cond.sanitized(cx.db().dialect())
}

fn bound(cx: &Cx, cond: RawCond) -> loco_orm::Result<String> {
    cond.bound(cx.db().dialect())
}

#[tokio::test]
async fn sanitize__test_sanitize_sql_array_handles_string_interpolation() {
    let cx = Cx::new(&[]).await;
    let s = |v: &str| sanitized(&cx, condition("name='%s'").bind(v.to_owned())).unwrap();
    check("L15", &s("Bambi"));
    unchecked("L16", &["assert"], MB_CHARS);
    check("L17", &s("Bambi"));
    check("L21", &s("Bambi\nand\nThumper"));
    unchecked("L23", &["assert"], MB_CHARS);
    check("L24", &s("Bambi\nand\nThumper"));
}

#[tokio::test]
async fn sanitize__test_sanitize_sql_array_handles_bind_variables() {
    let cx = Cx::new(&[]).await;
    let s = |v: &str| sanitized(&cx, condition("name=?").bind(v.to_owned())).unwrap();
    check("L30", &s("Bambi"));
    unchecked("L31", &["assert"], MB_CHARS);
    check("L32", &s("Bambi"));
    check("L35", &s("Bambi\nand\nThumper"));
    unchecked("L36", &["assert"], MB_CHARS);
    check("L37", &s("Bambi\nand\nThumper"));
}

#[tokio::test]
async fn sanitize__test_sanitize_sql_array_handles_named_bind_variables() {
    let cx = Cx::new(&[]).await;
    let named = |text: &str, name: &str| {
        sanitized(&cx, condition(text).bind_named("name", name.to_owned()))
    };
    check("L43", &named("name=:name", "Bambi").unwrap());
    check(
        "L47",
        &sanitized(
            &cx,
            condition("name=:name AND id=:id")
                .bind_named("name", "Bambi".to_owned())
                .bind_named("id", 1_i64),
        )
        .unwrap(),
    );
    check("L51", &named("name=:name", "Bambi\nand\nThumper").unwrap());
    check(
        "L52",
        &named("name=:name AND name2=:name", "Bambi\nand\nThumper").unwrap(),
    );
}

#[tokio::test]
async fn sanitize__test_sanitize_sql_array_handles_empty_statement() {
    let cx = Cx::new(&[]).await;
    check("L70", &sanitized(&cx, condition("")).unwrap());
}

#[tokio::test]
async fn sanitize__test_bind_arity() {
    let cx = Cx::new(&[]).await;
    check_holds("L132", bound(&cx, condition("")).is_ok());
    check_err("L133", &bound(&cx, condition("").bind(1_i64)));
    check_err("L135", &bound(&cx, condition("?")));
    check_holds("L136", bound(&cx, condition("?").bind(1_i64)).is_ok());
    check_err("L137", &bound(&cx, condition("?").bind(1_i64).bind(1_i64)));
}

#[tokio::test]
async fn sanitize__test_named_bind_variables() {
    let cx = Cx::new(&[]).await;
    check(
        "L145",
        &bound(&cx, condition(":a").bind_named("a", 1_i64)).unwrap(),
    );
    check(
        "L146",
        &bound(&cx, condition(":a :a").bind_named("a", 1_i64)).unwrap(),
    );
    check_holds(
        "L149",
        bound(
            &cx,
            condition("'+00:00'").bind_named("foo", "bar".to_owned()),
        )
        .is_ok(),
    );
}

#[tokio::test]
async fn sanitize__test_named_bind_arity() {
    let cx = Cx::new(&[]).await;
    let name = || condition("name = :name");
    check_holds(
        "L153",
        bound(&cx, name().bind_named("name", "37signals".to_owned())).is_ok(),
    );
    check_holds(
        "L154",
        bound(
            &cx,
            name()
                .bind_named("name", "37signals".to_owned())
                .bind_named("id", 1_i64),
        )
        .is_ok(),
    );
    check_err("L155", &bound(&cx, name().bind_named("id", 1_i64)));
}

/// `class SimpleEnumerable; include Enumerable`: a collection of its own, given to a bind as it is.
struct SimpleEnumerable<T>(Vec<T>);

impl<T> IntoIterator for SimpleEnumerable<T> {
    type Item = T;
    type IntoIter = std::vec::IntoIter<T>;
    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

#[tokio::test]
async fn sanitize__test_bind_enumerable() {
    let cx = Cx::new(&[]).await;
    let abc = || ["a", "b", "c"].map(str::to_owned).to_vec();
    let ints = || vec![1_i64, 2, 3];
    let bind = |values| bound(&cx, condition("?").bind_list(values)).unwrap();
    let texts = |values| bound(&cx, condition("?").bind_list(values)).unwrap();
    check("L176", &bind(ints()));
    check("L178", &texts(abc()));
    let named = |c: RawCond| bound(&cx, c).unwrap();
    check("L183", &named(condition(":a").bind_named_list("a", ints())));
    check("L185", &named(condition(":a").bind_named_list("a", abc())));
    let c = condition("?").bind_list(SimpleEnumerable(ints()));
    check("L190", &named(c));
    let c = condition("?").bind_list(SimpleEnumerable(abc()));
    check("L192", &named(c));
    let c = condition(":a").bind_named_list("a", SimpleEnumerable(ints()));
    check("L197", &named(c));
    let c = condition(":a").bind_named_list("a", SimpleEnumerable(abc()));
    check("L199", &named(c));
}

#[tokio::test]
async fn sanitize__test_bind_empty_enumerable() {
    let cx = Cx::new(&[]).await;
    let empty = || Vec::<i64>::new();
    check(
        "L204",
        &bound(&cx, condition("?").bind_list(empty())).unwrap(),
    );
    check(
        "L205",
        &bound(&cx, condition(" in (?)").bind_list(empty())).unwrap(),
    );
    check(
        "L206",
        &bound(&cx, condition("foo in (?)").bind_list(empty())).unwrap(),
    );
}

#[tokio::test]
async fn sanitize__test_bind_range() {
    let cx = Cx::new(&[]).await;
    check(
        "L215",
        &bound(&cx, condition("?").bind_list(0_i64..=0)).unwrap(),
    );
    check(
        "L216",
        &bound(&cx, condition("?").bind_list(1_i64..=3)).unwrap(),
    );
    // `"a"..."d"`
    let letters = ('a'..'d').map(String::from);
    check(
        "L218",
        &bound(&cx, condition("?").bind_list(letters)).unwrap(),
    );
}

#[tokio::test]
async fn sanitize__test_bind_empty_range() {
    let cx = Cx::new(&[]).await;
    check(
        "L223",
        &bound(&cx, condition("?").bind_list(0_i64..0)).unwrap(),
    );
    let none = ('a'..'a').map(String::from);
    check("L224", &bound(&cx, condition("?").bind_list(none)).unwrap());
}

#[tokio::test]
async fn sanitize__test_bind_empty_string() {
    let cx = Cx::new(&[]).await;
    check(
        "L229",
        &bound(&cx, condition("?").bind(String::new())).unwrap(),
    );
}

#[tokio::test]
async fn sanitize__test_bind_chars() {
    let cx = Cx::new(&[]).await;
    let b = |v: &str| bound(&cx, condition("name=?").bind(v.to_owned())).unwrap();
    let (bambi, thumper) = ("Bambi", "Bambi\nand\nThumper");
    check("L235", &b(bambi));
    check("L236", &b(thumper));
    unchecked("L237", &["assert"], MB_CHARS);
    check("L238", &b(bambi));
    unchecked("L241", &["assert"], MB_CHARS);
    check("L242", &b(thumper));
}

#[tokio::test]
async fn sanitize__test_named_bind_with_postgresql_type_casts() {
    let cx = Cx::new(&[]).await;
    let l = || {
        bound(
            &cx,
            condition(":a::integer '2009-01-01'::date").bind_named("a", "10".to_owned()),
        )
    };
    check_holds("L248", l().is_ok());
    check("L249", &l().unwrap());
}

#[tokio::test]
async fn sanitize__test_named_bind_with_literal_colons() {
    let cx = Cx::new(&[]).await;
    let date = || "2017/08/02 10:59:00".to_owned();
    check(
        "L253",
        &bound(
            &cx,
            condition("TO_TIMESTAMP(:date, 'YYYY/MM/DD HH12\\:MI\\:SS')")
                .bind_named("date", date()),
        )
        .unwrap(),
    );
    check_err(
        "L254",
        &bound(
            &cx,
            condition("TO_TIMESTAMP(:date, 'YYYY/MM/DD HH12:MI:SS')").bind_named("date", date()),
        ),
    );
}

#[tokio::test]
async fn sanitize__test_sanitize_sql_array_handles_relations() {
    use loco_orm_conformance::ar::assoc::Author;
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let d = cx.db().dialect();
    let david = Author::new()
        .set(Author::name, "David")
        .create()
        .on(&tx)
        .await
        .unwrap();
    // `david.posts.select(:id)`, a relation given as a value: its SQL goes in as written.
    let david_posts = david
        .related(Author::posts)
        .select(Post::id)
        .to_sql_inline(d)
        .unwrap();
    let pattern = r"(?i)\(\bselect\b.*?\bwhere\b.*?\)";
    let by_position = condition("id in (?)")
        .bind_sql(david_posts.clone())
        .sanitized(d)
        .unwrap();
    check_match("L62", &by_position, pattern);
    let by_name = condition("id in (:post_ids)")
        .bind_named_sql("post_ids", david_posts)
        .sanitized(d)
        .unwrap();
    check_match("L65", &by_name, pattern);
}
