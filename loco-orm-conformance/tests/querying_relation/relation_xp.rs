//! `relation/where_test.rb` and `relation/select_test.rb` rows left at na(R03) (unit XP, D3506):
//! `where(posts: { "id" => id })` is the typed condition on `posts.id`; a blank `where` (`[]`, `{}`,
//! `nil`, `""`) is `raw::condition("")`, which adds nothing; `select(posts: [:title, "title as
//! post_title"])` is a select of the column and a `sql::raw_expr`.

use loco_orm::raw::condition;
use loco_orm::sql::raw_expr;
use loco_orm::write::tracked::{attribute_names, read_attribute};
use loco_orm_conformance::ar::assoc::f1::Edge;
use loco_orm_conformance::ar::assoc::t3::{Reply, Topic as T3Topic};
use loco_orm_conformance::mig::Sym;
use loco_orm_conformance::models::{Post, Topic};
use loco_orm_conformance::oracle::unchecked;
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn relation__where__test_where_with_table_name() {
    let cx = Cx::new(&["posts"]).await;
    let tx = cx.tx().await;
    let post = Post::query()
        .order(Post::id.asc())
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let found = Post::filter(Post::id.eq(post.id))
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L381", &found);
}

#[tokio::test]
async fn relation__where__test_where_with_blank_conditions() {
    let cx = Cx::new(&["edges"]).await;
    let tx = cx.tx().await;
    // `[[], {}, nil, ""].each { |blank| Edge.where(blank).order("sink_id").to_a.size }`: the four
    // Ruby blanks are one Rust spelling.
    for _ in 0..4 {
        let rows = Edge::filter(condition(""))
            .order(Edge::sink_id.asc())
            .all()
            .on(&tx)
            .await
            .unwrap();
        check("L398", &i64::try_from(rows.len()).unwrap());
    }
}

#[tokio::test]
async fn relation__select__test_select_with_hash_argument_without_aliases() {
    let cx = Cx::new(&["posts"]).await;
    let tx = cx.tx().await;
    let (title, post_title) = Post::query()
        .order(Post::id.asc())
        .select((Post::title, raw_expr::<String>("title as post_title")))
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L106", &title);
    check("L107", &post_title);
}

// ---- custom selects as records (D3506, coordinator ruling): a `#[projection]` row ----------

use loco_orm_conformance::ar::assoc::r3::RPost;

/// `Post.select("posts.id AS field_alias")` read with its key (Rails adds `id` for `includes`).
#[loco_orm::projection(RPost)]
pub struct FieldAlias {
    pub id: Id<RPost>,
    #[select(raw_expr::<i64>("posts.id"))]
    pub field_alias: Option<i64>,
}

/// `.joins(:comments).includes(:comments).first.attributes.keys`: the names of the row's fields, when the alias holds
/// the post's id.
macro_rules! aliased_keys {
    ($key:literal, $row:ident) => {
        let cx = Cx::new(&["posts", "comments"]).await;
        let tx = cx.tx().await;
        let first = RPost::query()
            .joins(RPost::comments)
            .select_as::<$row>()
            .first()
            .on(&tx)
            .await
            .unwrap()
            .unwrap();
        let read = first.field_alias == Some(*first.id.get());
        let keys: &[&str] = if read { $row::ATTRIBUTE_NAMES } else { &[] };
        check($key, &keys);
    };
}

#[tokio::test]
async fn relation__select__test_aliased_select_using_as_with_joins_and_includes() {
    aliased_keys!("L179", FieldAlias);
}

#[tokio::test]
async fn relation__select__test_aliased_select_not_using_as_with_joins_and_includes() {
    // `"posts.id field_alias"`: the field is the alias, so both spellings of it are this row.
    aliased_keys!("L184", FieldAlias);
}

#[tokio::test]
async fn relation__select__test_star_select_with_joins_and_includes() {
    let cx = Cx::new(&["posts", "comments"]).await;
    let tx = cx.tx().await;
    // `select("posts.*").joins(:comments).includes(:comments).first.attributes.keys`: every column of posts and none of
    // comments, with the comments loaded beside the record.
    let first = RPost::query()
        .joins(RPost::comments)
        .includes(RPost::comments)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let keys: Vec<&str> = attribute_names::<RPost>()
        .into_iter()
        .filter(|name| read_attribute::<RPost>(&first, name).is_some())
        .collect();
    let loaded = !first.comments().is_empty();
    check("L189", if loaded { keys.as_slice() } else { &[] });
}

/// `Post.select("1", "foo()", :bar)`: what is not a column of the model is a typed expression.
#[tokio::test]
async fn relation__select__test_select_with_non_field_values() {
    let cx = Cx::new(&[]).await;
    let sql = Post::query()
        .select((
            raw_expr::<i32>("1"),
            raw_expr::<String>("foo()"),
            raw_expr::<String>("\"bar\""),
        ))
        .to_sql_inline(cx.db().dialect())
        .unwrap();
    check("L18", &sql);
}

/// `Post.select("1" => :a, "foo()" => :b, :bar => :c)`.
#[loco_orm::projection(Post)]
pub struct NonFields {
    #[select(raw_expr::<i32>("1"))]
    pub a: Option<i32>,
    #[select(raw_expr::<String>("foo()"))]
    pub b: Option<String>,
    #[select(raw_expr::<String>("\"bar\""))]
    pub c: Option<String>,
}

#[tokio::test]
async fn relation__select__test_select_with_non_field_hash_values() {
    let cx = Cx::new(&[]).await;
    let sql = Post::query()
        .select_as::<NonFields>()
        .to_sql_inline(cx.db().dialect())
        .unwrap();
    check("L24", &sql);
}

/// `Post.select("UPPER(title) AS title")`: a row with this one field.
#[loco_orm::projection(RPost)]
pub struct UpperTitle {
    #[select(raw_expr::<String>("UPPER(title)"))]
    pub title: Option<String>,
}

#[tokio::test]
async fn relation__select__test_non_select_columns_wont_be_loaded() {
    let cx = Cx::new(&["posts", "comments"]).await;
    let tx = cx.tx().await;
    let posts = || RPost::query().order(RPost::id.asc());
    let plain = posts().select_as::<UpperTitle>().first().on(&tx).await;
    let preload = posts()
        .preload(RPost::comments)
        .select_as::<UpperTitle>()
        .first()
        .on(&tx)
        .await;
    let eager = posts()
        .eager_load(RPost::comments)
        .select_as::<UpperTitle>()
        .first()
        .on(&tx)
        .await;
    for post in [plain, preload, eager] {
        let UpperTitle { title } = post.unwrap().unwrap();
        check("L151", &title);
        // `post.body` raises `MissingAttributeError`: the pattern above names every field the row has.
        unchecked(
            "L152",
            &["assert_raises"],
            "a field the select leaves out is not in the row's type, so reading it does not compile",
        );
    }
}

// ---- relation/mutation_test.rb, relation/predicate_builder_test.rb (D3507) ----

#[tokio::test]
async fn relation__mutation__test_merge_with_a_proc() {
    let _cx = Cx::new(&[]).await;
    // `relation.merge(-> { select(:foo) }).select_values`: the proc is a closure run on the
    // query.
    let merged = Post::query().merge_with(|q| q.select(raw_expr::<i64>("foo")));
    // `select(:foo)` names `foo` as a symbol; the select list holds its name.
    let values: Vec<Sym> = merged.select_values().iter().map(|v| Sym::new(v)).collect();
    check("L119", &values);
}

#[tokio::test]
async fn relation__predicate_builder__test_does_not_mutate() {
    let cx = Cx::new(&[]).await;
    let dialect = cx.db().dialect();
    // `Topic.where(defaults).to_sql` leaves `defaults` as it was: the conditions are a value
    // a second query is built from a clone of, and the first query's SQL is unchanged.
    let defaults = Topic::query()
        .filter(Topic::title.eq("rails"))
        .filter(Topic::approved.eq(true));
    let before = defaults.to_sql(dialect).unwrap();
    let _second = defaults
        .clone()
        .filter(Topic::id.eq(Id::new(1)))
        .to_sql(dialect)
        .unwrap();
    let after = defaults.to_sql(dialect).unwrap();
    check_held("L43", &["assert_equal"], before == after);
}

/// `to_sql` of a PostgreSQL-only text on either backend: Rails' regexp handler writes `~`, which
/// SQLite has no operator for, so the statement is read on the PostgreSQL dialect.
const PG: loco_orm::error::Dialect = loco_orm::error::Dialect::Postgres;

/// A table named with its schema: `"schema"."table"`.
#[loco_orm::model(table_name = "schema.table")]
pub struct SchemaTable {
    pub id: Id<SchemaTable>,
    pub column: String,
}

/// A model that refers to [`SchemaTable`]: naming that relation is a reference to `schema.table`.
#[loco_orm::model(table_name = "schema_owners")]
#[belongs_to(item: SchemaTable, foreign_key = item_id)]
pub struct SchemaOwner {
    pub id: Id<SchemaOwner>,
    pub item_id: Option<Id<SchemaTable>>,
}

#[tokio::test]
async fn relation__predicate_builder__test_registering_new_handlers() {
    let _cx = Cx::new(&[]).await;
    // `Topic.where(title: /rails/).to_sql`: the regexp is the `regexp` condition.
    let sql = Topic::filter(Topic::title.regexp("rails"))
        .to_sql_inline(PG)
        .unwrap();
    check_match("L19", &sql, r#""topics"\."title" ~ 'rails'"#);
}

#[tokio::test]
async fn relation__predicate_builder__test_registering_new_handlers_for_association() {
    let _cx = Cx::new(&[]).await;
    // `Reply.joins(:topic).where(topics: { title: /rails/ })`
    let sql = Reply::query()
        .joins(Reply::topic)
        .filter(T3Topic::title.regexp("rails"))
        .to_sql_inline(PG)
        .unwrap();
    check_match("L23", &sql, r#""topics"\."title" ~ 'rails'"#);
}

#[tokio::test]
async fn relation__predicate_builder__test_registering_new_handlers_for_joins() {
    let _cx = Cx::new(&[]).await;
    // `Reply.belongs_to :regexp_topic, -> { where(title: /rails/) }`, then `Reply.joins(:regexp_topic)`:
    // the association's own scope is the `scope =` of its declaration.
    let sql = Reply::query()
        .joins(Reply::regexp_topic)
        .to_sql_inline(PG)
        .unwrap();
    // Rails aliases the join `regexp_topic`; loco-orm names a self-join `<relation plural>_<parent table>`
    // (`join-alias-name`), so the pattern names the alias loco-orm writes.
    check_match("L29", &sql, r#""regexp_topics_topics"\."title" ~ 'rails'"#);
}

#[tokio::test]
async fn relation__predicate_builder__test_references_with_schema() {
    let _cx = Cx::new(&[]).await;
    // `PredicateBuilder.references(%w{schema.table.column})`: the tables a condition on the
    // schema-qualified column refers to.
    let q = SchemaOwner::query().references(SchemaOwner::item);
    check("L33", &q.references_values());
}

#[tokio::test]
async fn relation__predicate_builder__test_build_from_hash_with_schema() {
    let _cx = Cx::new(&[]).await;
    // `predicate_builder.build_from_hash("schema.table.column" => "value")`: a condition on the
    // schema-qualified column, read as the statement it writes.
    let sql = SchemaTable::filter(SchemaTable::column.eq("value"))
        .to_sql(PG)
        .unwrap();
    check_match("L37", &sql, "schema.+table.+column");
}
