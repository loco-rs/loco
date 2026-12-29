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
use loco_orm_conformance::oracle::{check_held, unchecked};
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
    // `[[], {}, nil, ""].each { |blank| Edge.where(blank).order("sink_id").to_a.size }`: an empty list of conditions is
    // both `[]` and `{}`, no condition is `nil`, a blank text is `""`.
    let blanks = [
        Edge::filter(loco_orm::Cond::<Edge>::all_of([])),
        Edge::filter(loco_orm::Cond::<Edge>::all_of([])),
        Edge::filter(None::<loco_orm::Cond<Edge>>),
        Edge::filter(condition("")),
    ];
    for blank in blanks {
        let rows = blank.order(Edge::sink_id.asc()).all().on(&tx).await;
        check("L398", &i64::try_from(rows.unwrap().len()).unwrap());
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

/// `Post` with `field_alias`, a name only a select list gives.
#[model(table_name = "posts")]
#[has_many(comments: loco_orm_conformance::ar::assoc::r3::RComment, foreign_key = post_id)]
pub struct AliasPost {
    pub id: Id<AliasPost>,
    #[transient]
    pub field_alias: Option<i64>,
}

/// `.joins(:comments).includes(:comments).first.attributes.keys`: the attributes the row holds, its key among them
/// though the list does not name it, when the alias holds a post's id.
macro_rules! aliased_keys {
    ($key:literal, $text:literal) => {
        let cx = Cx::new(&["posts", "comments"]).await;
        let tx = cx.tx().await;
        let (first, sql) = capture(
            AliasPost::query()
                .joins(AliasPost::comments)
                .includes(AliasPost::comments)
                .select_partial(raw_expr::<i64>($text).read_as(AliasPost::field_alias))
                .first()
                .on(&tx),
        )
        .await;
        let first = first.unwrap().unwrap();
        check_held(
            $key,
            &["assert_equal"],
            first.get(AliasPost::field_alias).unwrap().is_some() && sql.only().contains($text),
        );
        check($key, &first.attribute_names());
    };
}

#[tokio::test]
async fn relation__select__test_aliased_select_using_as_with_joins_and_includes() {
    aliased_keys!("L179#0", "posts.id");
}

#[tokio::test]
async fn relation__select__test_aliased_select_not_using_as_with_joins_and_includes() {
    // `"posts.id field_alias"`: `read_as` writes the alias, with its `AS`, so the form without it is not sent.
    aliased_keys!("L184#0", "posts.id");
}

#[tokio::test]
async fn relation__select__test_star_select_with_joins_and_includes() {
    let cx = Cx::new(&["posts", "comments"]).await;
    let tx = cx.tx().await;
    // A record always reads every column of its model, so `select("posts.*")` is no call here, and the keys are the
    // model's own.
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
            raw_expr::<String>(&loco_orm::raw::quoting::quote_table_name("bar")),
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

#[tokio::test]
async fn relation__select__test_non_select_columns_wont_be_loaded() {
    let cx = Cx::new(&["posts", "comments"]).await;
    let tx = cx.tx().await;
    // `Post.select("UPPER(title) AS title")`: a record with that one attribute.
    let title = || raw_expr::<String>("UPPER(title)").read_as(RPost::title);
    let posts = || RPost::query().order(RPost::id.asc());
    let plain = posts().select_partial(title()).first().on(&tx).await;
    let preload = posts()
        .preload(RPost::comments)
        .select_partial(title())
        .first()
        .on(&tx)
        .await;
    let eager = posts()
        .eager_load(RPost::comments)
        .select_partial(title())
        .first()
        .on(&tx)
        .await;
    for post in [plain, preload, eager] {
        let post = post.unwrap().unwrap();
        check("L151", &post.get(RPost::title));
        check_err("L152", &post.get(RPost::body));
    }
}

// ---- relation/mutation_test.rb, relation/predicate_builder_test.rb (D3507) ----

/// `relation.merge!(select: :foo)`: a Hash that names query methods is a closure that calls them.
#[tokio::test]
async fn relation__mutation__test_merge() {
    let _cx = Cx::new(&[]).await;
    let merged = Post::query().merge_with(|q| q.select(raw_expr::<i64>("foo")));
    unchecked(
        "L114",
        &["assert"],
        "a query method takes the query by value and gives it back: no second object is left to compare",
    );
    let values: Vec<Sym> = merged.select_values().iter().map(|v| Sym::new(v)).collect();
    check("L115", &values);
}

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
    // `Topic.where(defaults).to_sql` leaves `defaults` as it was: the conditions are a value, and a query takes a copy.
    let defaults = Topic::title.eq("rails") & Topic::approved.eq(true);
    let _ = Topic::filter(defaults.clone())
        .to_sql(cx.db().dialect())
        .unwrap();
    let held = Topic::filter(defaults).where_values_hash();
    check(
        "L43",
        &serde_json::json!({
            ":topics": { ":title": held.get(Topic::title) },
            "topics.approved": held.get(Topic::approved),
        }),
    );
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
        .references(Reply::regexp_topic)
        .to_sql_inline(PG)
        .unwrap();
    // Rails aliases the join `regexp_topic`; loco-orm names a self-join `<relation plural>_<parent table>`
    // (`join-alias-name`), so the pattern names the alias loco-orm writes.
    check_match("L29", &sql, r#""regexp_topics_topics"\."title" ~ 'rails'"#);
}

#[tokio::test]
async fn relation__predicate_builder__test_references_with_schema() {
    let _cx = Cx::new(&[]).await;
    // `PredicateBuilder.references(%w{schema.table.column})`: the table a condition on the schema-qualified column
    // refers to, read from the condition.
    let q = SchemaOwner::query()
        .joins(SchemaOwner::item)
        .filter(SchemaTable::column.eq("value"));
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
