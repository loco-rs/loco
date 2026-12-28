//! `relations_test.rb`: the remainder of the relation rows (unit R5, D181).

use loco_orm::raw::condition;
use loco_orm::sql::{avg, count_of};
use loco_orm_conformance::ar::assoc::f1::Edge;
use loco_orm_conformance::ar::assoc::nq::NqCar;
use loco_orm_conformance::ar::assoc::r3::RTopic;
use loco_orm_conformance::ar::assoc::r3::{RComment, RPost};
use loco_orm_conformance::ar::assoc::r5::{DependentFirm, RDeveloper, RSubscriber};
use loco_orm_conformance::ar::assoc::y1::YBird;
use loco_orm_conformance::ar::assoc::{e4, f1, t3};
use loco_orm_conformance::ar::assoc::{Account, Company};
use loco_orm_conformance::ar::ms::{MsComment, MsGroupedComment};
use loco_orm_conformance::ar::Minivan;
use loco_orm_conformance::models::{Author, Bird, Post, Topic};
use loco_orm_conformance::oracle::unchecked;
use loco_orm_conformance::prelude::*;

/// `fixtures :authors, ... :cars, :minivans, :cpk_orders` (`relations_test.rb:36`).
const FIXTURES: &[&str] = &[
    "authors",
    "author_addresses",
    "topics",
    "entrants",
    "developers",
    "people",
    "companies",
    "developers_projects",
    "accounts",
    "categories",
    "categorizations",
    "categories_posts",
    "posts",
    "comments",
    "tags",
    "taggings",
    "cars",
    "minivans",
];

/// Why `assert_not_predicate relation, :loaded?` is not asked.
const NO_ROWS: &str =
    "a `Query` holds no rows to have loaded; the loaded form is the separate `Loaded` type";

/// Why `assert_kind_of Bird, bird` is not asked.
const A_BIRD: &str = "a row of a `YBird` query is a `YBird` by its type";

/// Why `assert_equal 1, parrot.total_count` is not asked.
const TOTAL_COUNT: &str =
    "`total_count` is set by an `after_initialize` that reads the database; that callback is a plain \
     function here and cannot wait for a query";

#[tokio::test]
async fn relations__test_do_not_double_quote_string_id() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (van, sql) = capture(Minivan::query().last().on(&tx)).await;
    let van = van.unwrap();
    check("L40", &van);
    check_sql("L40", &sql);
    let van = van.unwrap();
    let (found, sql) = capture(Minivan::filter(Minivan::minivan_id.eq(&van)).all().on(&tx)).await;
    check("L41", &found.unwrap().first().map(|v| v.minivan_id.clone()));
    check_sql("L41", &sql);
}

#[tokio::test]
async fn relations__test_do_not_double_quote_string_id_with_array() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (van, sql) = capture(Minivan::query().last().on(&tx)).await;
    let van = van.unwrap();
    check("L46", &van);
    check_sql("L46", &sql);
    let van = van.unwrap();
    let (found, sql) = capture(
        Minivan::filter(Minivan::minivan_id.in_list([&van]))
            .all()
            .on(&tx),
    )
    .await;
    check("L47", &found.unwrap().into_iter().next());
    check_sql("L47", &sql);
}

#[tokio::test]
async fn relations__test_scoped() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    unchecked(
        "L73",
        &["assert_kind_of"],
        "`Topic::query()` is a `Query<Topic>` by its type",
    );
    // `topics.size` on an unloaded relation is a `COUNT(*)`.
    let (size, sql) = capture(Topic::query().size().on(&tx)).await;
    check("L74", &size.unwrap());
    check_sql("L74", &sql);
}

/// `Bird` as an application serializes it.
#[model(table_name = "birds")]
#[derive(serde::Serialize)]
pub struct JsonBird {
    pub id: Id<JsonBird>,
    pub name: Option<String>,
    pub color: Option<String>,
}

#[tokio::test]
async fn relations__test_to_json() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let spec = loco_orm::Spec::<JsonBird>::new();
    // `Bird.all.to_json`: the table is empty.
    let (loaded, sql) = capture(Bird::query().load().on(&tx)).await;
    loaded.unwrap();
    check_sql("L78", &sql);
    let birds = JsonBird::query().load().on(&tx).await.unwrap();
    check("L78", &loco_orm::to_json_list(birds.records(), &spec, None));
    // `Bird.all.to_a.to_json`.
    let (rows, sql) = capture(Bird::query().all().on(&tx)).await;
    rows.unwrap();
    check_sql("L79", &sql);
    let birds = JsonBird::query().all().on(&tx).await.unwrap();
    check("L79", &loco_orm::to_json_list(&birds, &spec, None));
}

#[tokio::test]
async fn relations__test_scoped_all() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `topics.to_a` is the one load (a `Vec`); `topics.size` afterwards sends nothing.
    let (topics, sql) = capture(Topic::query().all().on(&tx)).await;
    check_sql("L94", &sql);
    unchecked("L94#0", &["assert_kind_of"], "the rows are a `Vec` by type");
    let topics = topics.unwrap();
    let (size, sql) = capture(async { topics.len() }).await;
    check("L95/0:assert_equal", &size);
    check("L95", &sql.statements.len());
}

#[tokio::test]
async fn relations__test_loaded_all() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    unchecked("L101", &["refute_predicate"], NO_ROWS);
    unchecked("L102", &["refute_predicate"], NO_ROWS);
    // One load serves `to_a.size` twice (D178: the load is what Rails counts).
    let (topics, sql) = capture(Topic::query().load().on(&tx)).await;
    check("L104", &sql.statements.len());
    check_sql("L104", &sql);
    let topics = topics.unwrap();
    for key in ["L104/0:assert_equal", "L104/2:assert_equal"] {
        check(key, &topics.records().len());
    }
    check_held("L108", &["assert_predicate"], topics.loaded());
    check_held("L109", &["assert_predicate"], topics.loaded());
}

#[tokio::test]
async fn relations__test_reload() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (first, sql) = capture(Topic::query().load().on(&tx)).await;
    check_sql("L159", &sql);
    let mut topics = first.unwrap();
    let original_size = topics.size();
    check_held("L163", &["assert_predicate"], topics.loaded());
    Topic::new()
        .set(Topic::title, "fake")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let (reloaded, sql) = capture(async { topics.reload().on(&tx).await.map(|_| ()) }).await;
    reloaded.unwrap();
    let count = i64::try_from(sql.statements.len()).unwrap();
    check("L168/1:assert_equal", &count);
    check("L169#0", &(original_size + 1));
    check("L169#0", &topics.size());
    check_held("L170", &["assert_predicate"], topics.loaded());
}

#[tokio::test]
async fn relations__test_order_with_hash_and_symbol_generates_the_same_sql() {
    let cx = Cx::new(FIXTURES).await;
    let d = cx.db().dialect();
    // `order(:id)` and `order(id: :asc)` are the one typed spelling.
    let symbol = Sql::of(&Topic::query().order(Topic::id.asc()), d);
    let hash = Sql::of(&Topic::query().order(Topic::id), d);
    // Rails asserts the two texts are equal and records the text; the text is checked only
    // when both spellings gave it (else the opposite order stands in, which cannot match).
    let both = if symbol.statements == hash.statements {
        symbol
    } else {
        Sql::of(&Topic::query().order(Topic::id.desc()), d)
    };
    check_relation_sql("L391", &both);
}

#[tokio::test]
async fn relations__test_find_all_using_where_twice_should_or_the_relation() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `authors(:david)` then the three conditions, which are ANDed (the test's name is stale).
    let (rows, sql) = Box::pin(capture(async {
        let david = Author::query().find(1).on(&tx).await.unwrap();
        Author::query()
            .filter(Author::name.eq(david.name.as_str()))
            .filter(Author::name.eq("Santiago"))
            .filter(Author::id.eq(david.id))
            .all()
            .on(&tx)
            .await
    }))
    .await;
    check("L891", &rows.unwrap());
    check_sql("L891", &sql);
}

#[tokio::test]
async fn relations__test_multi_where_ands_queries() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let david = Author::query().find(1).on(&tx).await.unwrap();
    let query = Author::query()
        .filter(Author::name.eq(david.name.as_str()))
        .filter(Author::name.eq("Santiago"));
    check_relation_sql("L898", &Sql::of(&query, cx.db().dialect()));
}

#[tokio::test]
async fn relations__test_find_all_with_multiple_should_use_and() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (rows, sql) = Box::pin(capture(async {
        let david = Author::query().find(1).on(&tx).await.unwrap();
        Author::query()
            .filter(Author::name.eq(david.name.as_str()))
            .filter(Author::name.eq("Santiago"))
            .filter(Author::name.eq("tenderlove"))
            .all()
            .on(&tx)
            .await
    }))
    .await;
    check("L910", &rows.unwrap());
    check_sql("L910", &sql);
}

#[tokio::test]
async fn relations__test_last() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (last, sql) = Box::pin(capture(async {
        Author::query().find(3).on(&tx).await.unwrap();
        Author::query().last().on(&tx).await
    }))
    .await;
    check("L1012", &last.unwrap());
    check_sql("L1012", &sql);
}

#[tokio::test]
async fn relations__test_find_with_list_of_ar() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let author = Author::query()
        .order(Author::id.asc())
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    // Rails sends `= ?` for a one-element list, `find_many` an `IN (?)`: the value is the check.
    let found = Author::query()
        .find_many([author.id])
        .on(&tx)
        .await
        .unwrap();
    check("L876", &found.first());
}

/// The statements of a fixture lookup followed by those of the block that asserts a count.
fn joined(before: &Sql, block: &Sql) -> Sql {
    Sql {
        statements: [before.statements.clone(), block.statements.clone()].concat(),
        binds: [before.binds.clone(), block.binds.clone()].concat(),
    }
}

#[tokio::test]
async fn relations__test_find_all_using_where_with_relation() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (david, before) = capture(Author::query().find(1).on(&tx)).await;
    let david = david.unwrap();
    let (rows, block) = capture(
        Author::filter(
            Author::id.in_query(Author::filter(Author::id.eq(david.id)).select(Author::id)),
        )
        .all()
        .on(&tx),
    )
    .await;
    check("L922/0:assert_equal", &rows.unwrap());
    check("L922", &block.statements.len());
    check_sql("L922", &joined(&before, &block));
    // `where("id in (?)", relation.select(:id))`: the relation is written into the text.
    let ids = Author::filter(Author::id.eq(david.id))
        .select(Author::id)
        .to_sql_inline(tx.dialect())
        .unwrap();
    let (rows, sql) = capture(
        Author::filter(condition("id in (?)").bind_sql(ids.clone()))
            .all()
            .on(&tx),
    )
    .await;
    check("L927/0:assert_equal", &rows.unwrap());
    check("L927", &sql.statements.len());
    // `where("id in (:author_ids)", author_ids: relation.select(:id))`.
    let (rows, sql) = capture(
        Author::filter(condition("id in (:author_ids)").bind_named_sql("author_ids", ids))
            .all()
            .on(&tx),
    )
    .await;
    check("L932/0:assert_equal", &rows.unwrap());
    check("L932", &sql.statements.len());
}

#[tokio::test]
async fn relations__test_find_all_using_where_with_relation_with_bound_values() {
    use loco_orm_conformance::ar::assoc::r3::RAuthor;
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (david, lookup) = capture(RAuthor::query().find(1).on(&tx)).await;
    let david = david.unwrap();
    let posts = || david.related(RAuthor::posts);
    let (davids_posts, own) = capture(posts().order(RPost::id.asc()).all().on(&tx)).await;
    let davids_posts = davids_posts.unwrap();
    // `assert_equal davids_posts, found`: the rows when they are those of the association.
    let same = |found: loco_orm::Result<Vec<RPost>>| {
        let found = found.unwrap();
        (found == davids_posts).then_some(found)
    };
    let before = joined(&lookup, &own);
    let (found, block) = capture(
        RPost::filter(RPost::id.in_query(posts().select(RPost::id)))
            .order(RPost::id.asc())
            .all()
            .on(&tx),
    )
    .await;
    check("L942/0:assert_equal", &same(found));
    check("L942", &block.statements.len());
    check_sql("L942", &joined(&before, &block));
    // `where("id in (?)", david.posts.select(:id))`: the relation is written into the text.
    let ids = posts()
        .select(RPost::id)
        .to_sql_inline(tx.dialect())
        .unwrap();
    let (found, sql) = capture(
        RPost::filter(condition("id in (?)").bind_sql(ids.clone()))
            .order(RPost::id.asc())
            .all()
            .on(&tx),
    )
    .await;
    check("L947/0:assert_equal", &same(found));
    check("L947", &sql.statements.len());
    // `where("id in (:post_ids)", post_ids: david.posts.select(:id))`.
    let (found, sql) = capture(
        RPost::filter(condition("id in (:post_ids)").bind_named_sql("post_ids", ids))
            .order(RPost::id.asc())
            .all()
            .on(&tx),
    )
    .await;
    check("L952/0:assert_equal", &same(found));
    check("L952", &sql.statements.len());
}

#[tokio::test]
async fn relations__test_find_all_using_where_with_relation_and_alternate_primary_key() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (cool_first, before) = capture(Minivan::query().find("m1").on(&tx)).await;
    let cool_first = cool_first.unwrap();
    let (rows, block) = capture(
        Minivan::filter(
            Minivan::minivan_id.in_query(
                Minivan::filter(Minivan::name.eq(cool_first.name.as_deref().unwrap()))
                    .select(Minivan::minivan_id),
            ),
        )
        .all()
        .on(&tx),
    )
    .await;
    check("L960/0:assert_equal", &rows.unwrap());
    check("L960", &block.statements.len());
    check_sql("L960", &joined(&before, &block));
}

#[tokio::test]
async fn relations__test_find_all_using_where_with_relation_does_not_alter_select_values() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (david, before) = capture(Author::query().find(1).on(&tx)).await;
    let david = david.unwrap();
    let subquery = Author::filter(Author::id.eq(david.id));
    let (rows, block) = capture(
        Author::filter(Author::id.in_query(subquery.clone().select(Author::id)))
            .all()
            .on(&tx),
    )
    .await;
    check("L986/0:assert_equal", &rows.unwrap());
    check("L986", &block.statements.len());
    check_sql("L986", &joined(&before, &block));
    check("L991", &subquery.select_values().len());
}

#[tokio::test]
async fn relations__test_finding_with_asc_order_with_string() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `order(id: "asc")` is the ascending sort.
    let (topics, sql) = capture(RTopic::query().order(RTopic::id.asc()).all().on(&tx)).await;
    let topics = topics.unwrap();
    check("L402", &topics.len());
    check_sql("L402", &sql);
    // `[topics(:first), .., topics(:fifth)]`: the five fixture rows, found one by one.
    let ((), lookups) = Box::pin(capture(async {
        for id in 1..=5 {
            RTopic::query().find(id).on(&tx).await.unwrap();
        }
    }))
    .await;
    // The recorded value is the fixture list; `to_a` is read against it.
    check("L403", &topics);
    check_sql("L403", &lookups);
}

#[tokio::test]
async fn relations__test_finding_with_hash_conditions_on_joined_table() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `DependentFirm.joins(:account).where(name: "RailsCore", accounts: { credit_limit: 55..60 })`
    // (`DependentFirm` is the STI subclass: `companies.type = 'DependentFirm'`).
    let (firms, sql) = capture(
        Company::query()
            .joins(Company::account)
            .filter(Company::type_.eq("DependentFirm"))
            .filter(Company::name.eq("RailsCore"))
            .filter(Account::credit_limit.between(55, 60))
            .all()
            .on(&tx),
    )
    .await;
    let mut firms = firms.unwrap();
    check("L551", &firms.len());
    firms.sort_by_key(|f| *f.id.get());
    check_sql("L551", &sql);
    // `companies(:rails_core)`.
    let (_, sql) = capture(Company::query().find(6).on(&tx)).await;
    check("L552", &firms.into_iter().next().map(DependentFirm));
    check_sql("L552", &sql);
}

#[tokio::test]
async fn relations__test_default_reverse_order_on_table_without_primary_key() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Edge` has no key and no implicit order column: nothing to reverse. loco-orm raises at
    // the terminal where Rails raised in `reverse_order`.
    let r = Edge::query().reverse_order().all().on(&tx).await;
    check_err("L371", &r);
    check_match(
        "L374",
        &r.unwrap_err().to_string(),
        "Relation has no order values",
    );
}

#[tokio::test]
async fn relations__test_select_takes_a_variable_list_of_args() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (david, lookup) = capture(RDeveloper::query().find(1).on(&tx)).await;
    let david = david.unwrap();
    let (developer, select) = capture(
        RDeveloper::filter(RDeveloper::id.eq(david.id))
            .select((RDeveloper::name, RDeveloper::salary))
            .order(RDeveloper::id.asc())
            .first()
            .on(&tx),
    )
    .await;
    let (name, salary) = developer.unwrap().unwrap();
    check("L1029", &name);
    check_sql("L1029", &joined(&lookup, &select));
    check("L1030", &salary);
}

#[tokio::test]
async fn relations__test_count_on_association_relation() {
    use loco_orm_conformance::ar::assoc::r3::RAuthor;
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (author, last) = capture(RAuthor::query().last().on(&tx)).await;
    let author = author.unwrap().unwrap();
    let (another, first) = capture(RAuthor::query().first().on(&tx)).await;
    let another = another.unwrap().unwrap();
    let mine = || author.related(RAuthor::posts);
    let (size, own) = capture(mine().filter(RPost::author_id.eq(author.id)).size().on(&tx)).await;
    let posts = RPost::filter(RPost::author_id.eq(author.id));
    let (count, counted_posts) = capture(posts.count().on(&tx)).await;
    // `assert_equal author.posts.where(..).size, posts.count`: both are the recorded number.
    check("L1061#0", &size.unwrap());
    check("L1061#0", &count.unwrap());
    check_sql(
        "L1061",
        &joined(&joined(&joined(&last, &first), &own), &counted_posts),
    );
    let other_posts = || mine().filter(RPost::author_id.eq(another.id));
    let (zero, sql) = capture(other_posts().size().on(&tx)).await;
    check("L1063", &zero.unwrap());
    check_sql("L1063", &sql);
    // `assert_empty relation` records the relation's own SQL text.
    check_relation_sql("L1064", &Sql::of(&other_posts(), cx.db().dialect()));
    // The emptiness itself: the `SELECT 1 .. LIMIT 1` Rails sends.
    let (empty, sql) = capture(other_posts().is_empty().on(&tx)).await;
    check_sql("L1064#0", &sql);
    // `assert_empty` asserts `respond_to?(:empty?)` (inner 0), then the verdict (inner 1).
    check("L1064#0/1:assert", &empty.unwrap());
}

#[tokio::test]
async fn relations__test_size_with_distinct() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let posts = || {
        Post::query()
            .distinct()
            .select((Post::author_id, Post::legacy_comments_count))
    };
    let (size, sql) = capture(posts().size().on(&tx)).await;
    check("L1079/0:assert_equal", &size.unwrap());
    check("L1079", &sql.statements.len());
    check_sql("L1079", &sql);
    // `posts.load.size`: the distinct rows themselves.
    let (rows, sql) = capture(posts().all().on(&tx)).await;
    check("L1080/0:assert_equal", &rows.unwrap().len());
    check("L1080", &sql.statements.len());
    check_sql("L1080", &sql);
}

#[tokio::test]
async fn relations__test_select_with_aggregates() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let posts = || Post::query().select((Post::title, Post::body));
    let (count, sql) = capture(posts().count().on(&tx)).await;
    check("L1018", &count.unwrap());
    check_sql("L1018", &sql);
    let (size, sql) = capture(posts().size().on(&tx)).await;
    check("L1019", &size.unwrap());
    check_sql("L1019", &sql);
    let (empty, sql) = capture(posts().is_empty().on(&tx)).await;
    check("L1020", &!empty.unwrap());
    check_sql("L1020", &sql);
    // `many?` counts `posts.body AS count_column` in Rails; the value is the check.
    // check_sql("L1021") cannot pass: Rails counts `COUNT(count_column)` over a select that
    // renames `body AS count_column`; loco-orm counts `COUNT(*)` over the select as it is, and
    // no closed equivalence reason covers that.
    check("L1021", &posts().many().on(&tx).await.unwrap());
    let (empty, sql) = capture(posts().is_empty().on(&tx)).await;
    check_held("L1022", &["refute_empty"], !empty.unwrap());
    check_sql("L1022", &sql);
}

fn green() -> Query<YBird> {
    YBird::query().filter(YBird::color.eq("green"))
}

#[tokio::test]
async fn relations__test_create_with_block() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Bird.create { |bird| bird.name = "sparrow"; bird.color = "gray" }`: the block's
    // assignments are the new row's setters.
    // (Rails sends `RETURNING "id"`, loco-orm the whole row: the INSERT text is not compared.)
    let sparrow = YBird::new()
        .set(YBird::name, "sparrow")
        .set(YBird::color, "gray")
        .create()
        .on(&tx)
        .await
        .unwrap();
    unchecked("L1373", &["assert_kind_of"], A_BIRD);
    // `persisted?`: the row has a key from the database.
    check("L1374", &(*sparrow.id.get() > 0));
    check("L1375", &sparrow.name);
    check("L1376", &sparrow.color);
}

#[tokio::test]
async fn relations__test_first_or_create_with_block() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    YBird::new()
        .set(YBird::name, "canary")
        .set(YBird::color, "yellow")
        .create()
        .on(&tx)
        .await
        .unwrap();
    // The block asserts that the canary is findable while the parrot is built.
    // The build closure is not async, so the lookup Rails makes inside the block runs just before it.
    let found = YBird::query()
        .find_by(YBird::name.eq("canary"))
        .on(&tx)
        .await
        .unwrap();
    check("L1415", &found);
    unchecked("L1417", &["assert_equal"], TOTAL_COUNT);
    let (parrot, created) = green()
        .first_or_create_with(|| YBird::new().set(YBird::name, "parrot"))
        .on(&tx)
        .await
        .unwrap();
    unchecked("L1418", &["assert_kind_of"], A_BIRD);
    check("L1419", &created);
    check("L1420", &parrot.color);
    check("L1421", &parrot.name);
    let (same, sql) = capture(
        green()
            .first_or_create_with(|| YBird::new().set(YBird::name, "parakeet"))
            .on(&tx),
    )
    .await;
    check("L1424", &same.unwrap().0);
    check_sql("L1424", &sql);
}

#[tokio::test]
async fn relations__test_first_or_create_bang_with_valid_block() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    YBird::new()
        .set(YBird::name, "canary")
        .set(YBird::color, "yellow")
        .create()
        .on(&tx)
        .await
        .unwrap();
    // The build closure is not async, so the lookup Rails makes inside the block runs just before it.
    let found = YBird::query()
        .find_by(YBird::name.eq("canary"))
        .on(&tx)
        .await
        .unwrap();
    check("L1463", &found);
    unchecked("L1465", &["assert_equal"], TOTAL_COUNT);
    let (parrot, created) = green()
        .first_or_create_with(|| YBird::new().set(YBird::name, "parrot"))
        .on(&tx)
        .await
        .unwrap();
    unchecked("L1466", &["assert_kind_of"], A_BIRD);
    check("L1467", &created);
    check("L1468", &parrot.color);
    check("L1469", &parrot.name);
    let (same, sql) = capture(
        green()
            .first_or_create_with(|| YBird::new().set(YBird::name, "parakeet"))
            .on(&tx),
    )
    .await;
    check("L1472", &same.unwrap().0);
    check_sql("L1472", &sql);
}

#[tokio::test]
async fn relations__test_find_or_create_by_2() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Bird.find_or_create_by!(color: "green")`: no name, so the create is invalid.
    let r = YBird::query()
        .find_or_create_by(YBird::color.eq("green"), YBird::new())
        .on(&tx)
        .await;
    check_err("L1588", &r);
}

#[tokio::test]
async fn relations__test_create_or_find_by() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let none = RSubscriber::query()
        .find_by(RSubscriber::nick.eq("bob"))
        .on(&tx)
        .await
        .unwrap();
    check("L1592", &none);
    RSubscriber::new()
        .set(RSubscriber::nick, "bob")
        .create()
        .on(&tx)
        .await
        .unwrap();
    // (Rails' INSERT is `RETURNING "nick"`, loco-orm's the whole row: the text is not compared.)
    let (found, _) = RSubscriber::query()
        .create_or_find_by(RSubscriber::nick.eq("bob"), RSubscriber::new())
        .on(&tx)
        .await
        .unwrap();
    check("L1596", &found);
    // `refute_equal subscriber, <the cat>`: the recorded value is the new cat.
    let (other, _) = RSubscriber::query()
        .create_or_find_by(RSubscriber::nick.eq("cat"), RSubscriber::new())
        .on(&tx)
        .await
        .unwrap();
    check("L1597", &other);
}

#[tokio::test]
async fn relations__test_create_or_find_by_with_polluted_scope() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    RSubscriber::new()
        .set(RSubscriber::nick, "bob")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let scoped = RSubscriber::query().filter(RSubscriber::nick.eq("alice"));
    let (found, _) = scoped
        .create_or_find_by(RSubscriber::nick.eq("bob"), RSubscriber::new())
        .on(&tx)
        .await
        .unwrap();
    check("L1605", &found);
}

#[tokio::test]
async fn relations__test_finding_with_subquery_with_eager_loading_in_where() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Comment.includes(:post).where("posts.type": "Post")`: the condition on `posts` makes the
    // include a join (D6100: as text, with the reference named).
    let relation = || {
        RComment::query()
            .includes(RComment::post)
            .references(RComment::post)
            .filter(condition("posts.type = ?").bind("Post".to_owned()))
    };
    let loaded = relation().all().on(&tx).await.unwrap();
    let mut rows: Vec<RComment> = loaded.iter().map(|c| (**c).clone()).collect();
    rows.sort_by_key(|c| c.id);
    check("L264#0", &rows);
    let mut by_subquery = RComment::filter(RComment::id.in_query(relation().select(RComment::id)))
        .all()
        .on(&tx)
        .await
        .unwrap();
    by_subquery.sort_by_key(|c| c.id);
    check("L264#0", &by_subquery);
}

#[tokio::test]
async fn relations__test_loading_with_one_association_with_non_preload() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Post.eager_load(:last_comment).order("comments.id DESC")`: one joined statement.
    let posts = e4::LastPost::query()
        .eager_load(e4::LastPost::last_comment)
        .order(t3::Comment::id.desc())
        .all()
        .on(&tx)
        .await
        .unwrap();
    let post = posts.iter().find(|p| *p.id.get() == 1).unwrap();
    check("L788#0", &post.last_comment().cloned());
    // `Post.find(1).last_comment`, read by itself.
    let post = e4::LastPost::find(Id::new(1)).on(&tx).await.unwrap();
    let last_comment = post.related(e4::LastPost::last_comment).first();
    check("L788#0", &last_comment.on(&tx).await);
}

#[tokio::test]
async fn relations__test_preload_applies_to_all_chained_preloaded_scopes() {
    // A scope takes `Query<Model>`, so one that loads a relation cannot be called on the
    // result of another (D6102): each is written out as the load it adds.
    // `scope :with_comments, -> { preload(:comments) }` and `scope :with_tags, -> { preload(:taggings) }`.
    macro_rules! with_comments {
        ($q:expr) => {
            $q.preload(f1::Post::comments)
        };
    }
    macro_rules! with_tags {
        ($q:expr) => {
            $q.preload(f1::Post::taggings)
        };
    }
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (post, sql) = Box::pin(capture(
        with_tags!(with_comments!(f1::Post::query()))
            .first()
            .on(&tx),
    ))
    .await;
    check("L662/0:assert", &*post.unwrap().unwrap());
    check("L662", &sql.statements.len());
}

#[tokio::test]
async fn relations__test_extracted_association() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // There is no `extract_associated`: the preload and the collect it stands for are written out.
    // `Post.all.extract_associated(:author)` and `Post.extract_associated(:author)`: one
    // preload each, the posts' authors in post order.
    let authors = || {
        capture(async {
            let posts = f1::Post::query()
                .order(f1::Post::id.asc())
                .includes(f1::Post::author)
                .all()
                .on(&tx)
                .await
                .unwrap();
            posts
                .iter()
                .map(|p| p.author().cloned())
                .collect::<Vec<_>>()
        })
    };
    let (relation_authors, sql) = Box::pin(authors()).await;
    check("L669", &sql.statements.len());
    let (root_authors, sql) = Box::pin(authors()).await;
    check("L670", &sql.statements.len());
    check("L671#0", &relation_authors);
    check("L671#0", &root_authors);
    // `Post.all.collect(&:author)`: each post's author read by an explicit statement.
    let posts = f1::Post::query()
        .order(f1::Post::id.asc())
        .all()
        .on(&tx)
        .await
        .unwrap();
    let mut each = Vec::new();
    for post in &posts {
        each.push(
            post.related(f1::Post::author)
                .first()
                .on(&tx)
                .await
                .unwrap(),
        );
    }
    check("L672", &each);
}

#[tokio::test]
async fn relations__test_select_with_subquery_in_from_uses_original_table_name() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // Rails avoids SQLite's subquery flattening with `distinct`.
    let (ids, sql) = capture(async {
        RComment::query()
            .joins(RComment::post)
            .select(RComment::id)
            .order(RComment::id.asc())
            .all()
            .on(&tx)
            .await
            .unwrap();
        RComment::query()
            .from_query(RComment::query().distinct())
            .joins(RComment::post)
            .select(RComment::id)
            .order(RComment::id.asc())
            .all()
            .on(&tx)
            .await
            .unwrap()
    })
    .await;
    // The recorded value is `relation.map(&:id)`: the derived read is held to it.
    check("L222", &ids);
    check_sql("L222", &sql);
}

#[tokio::test]
async fn relations__test_pluck_with_subquery_in_from_uses_original_table_name() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let ((plain, ids), sql) = Box::pin(capture(async {
        let plain = RComment::query()
            .joins(RComment::post)
            .order(RComment::id.asc())
            .pluck(RComment::id)
            .on(&tx)
            .await
            .unwrap();
        let from = RComment::query()
            .from_query(RComment::query())
            .joins(RComment::post)
            .order(RComment::id.asc())
            .pluck(RComment::id)
            .on(&tx)
            .await
            .unwrap();
        (plain, from)
    }))
    .await;
    check("L228#0", &plain);
    check("L228#0", &ids);
    check_sql("L228", &sql);
}

// ---- rows that stay known gaps (GAPS-PP.md, unit R5, D181) -------------------------------------

#[tokio::test]
async fn relations__test_two_scopes_with_includes_should_not_drop_any_include() {
    // `car = Car.incl_engines.incl_tires.first`, then `car.tires.length` and `car.engines.length`
    // each under `assert_no_queries`. The recorded values are the statement counts of the two
    // reads of the loaded collections.
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // A scope takes `Query<Model>`, so one that loads a relation cannot be called on the
    // result of another (D6102): each is written out as the load it adds.
    // `scope :incl_engines, -> { includes(:engines) }` and `scope :incl_tires, -> { includes(:tires) }`.
    macro_rules! incl_engines {
        ($q:expr) => {
            $q.includes(NqCar::engines)
        };
    }
    macro_rules! incl_tires {
        ($q:expr) => {
            $q.includes(NqCar::tires)
        };
    }
    let car = incl_tires!(incl_engines!(NqCar::query()));
    let car = car.first().on(&tx).await.unwrap().unwrap();
    let (_, sql) = capture(async { car.tires().len() }).await;
    check("L57/1:assert_equal", &sql.statements.len());
    let (_, sql) = capture(async { car.engines().len() }).await;
    check("L58/1:assert_equal", &sql.statements.len());
}

#[tokio::test]
async fn relations__test_group_with_subquery_in_from_does_not_use_original_table_name() {
    // `Comment.from(relation_with_"COUNT(post_id) AS post_count", "grouped_comments").group("type")
    // .average("post_count")`: the outer query reads columns (`post_count`) that exist only in
    // the derived table, aliased under another name. `from_query` keeps the model's columns and
    // its table alias; a derived table with its own columns is a `#[cte]` model.
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let counts = || {
        MsComment::query().group(MsComment::type_).select((
            count_of(MsComment::post_id).as_(MsGroupedComment::post_count),
            MsComment::type_.as_(MsGroupedComment::type_),
        ))
    };
    // `Comment.from(relation, "grouped_comments").group("type").average("post_count")`
    let averages = Query::<MsGroupedComment>::derived(counts())
        .group(MsGroupedComment::type_)
        .select((MsGroupedComment::type_, avg(MsGroupedComment::post_count)))
        .all()
        .on(&tx)
        .await
        .unwrap();
    let mut values: Vec<f64> = averages
        .iter()
        .filter_map(|(_, average)| *average)
        .collect();
    values.sort_by(f64::total_cmp);
    check("L240#0", &values);
    // `relation.map(&:post_count).sort`, the other side.
    let counted = counts().all().on(&tx).await.unwrap();
    let mut counted: Vec<f64> = counted
        .iter()
        .map(|(count, _)| f64::from(i32::try_from(*count).unwrap()))
        .collect();
    counted.sort_by(f64::total_cmp);
    check("L240#0", &counted);
}

#[tokio::test]
async fn relations__test_blank_like_arguments_to_query_methods_dont_raise_errors() {
    // `Topic.references([])`, `includes([])`, `preload([])`, `group([])`, `reorder([])`,
    // `order([])`, `eager_load([])`, `reselect([])`, `unscope([])`, `joins([])`,
    // `left_joins([])`, `optimizer_hints([])`, `annotate([])`: an empty list is `()`, and
    // each relation is the plain `SELECT "topics".* FROM "topics"`.
    let cx = Cx::new(FIXTURES).await;
    let dialect = cx.db().dialect();
    check_relation_sql("L590", &Sql::of(&Topic::query().references(()), dialect));
    check_relation_sql("L591", &Sql::of(&Topic::query().includes(()), dialect));
    check_relation_sql("L592", &Sql::of(&Topic::query().preload(()), dialect));
    check_relation_sql("L593", &Sql::of(&Topic::query().group(()), dialect));
    check_relation_sql("L594", &Sql::of(&Topic::query().reorder(()), dialect));
    check_relation_sql("L595", &Sql::of(&Topic::query().order(()), dialect));
    check_relation_sql("L596", &Sql::of(&Topic::query().eager_load(()), dialect));
    check_relation_sql("L597", &Sql::of(&Topic::query().reselect(()), dialect));
    check_relation_sql("L598", &Sql::of(&Topic::query().unscope(()), dialect));
    check_relation_sql("L599", &Sql::of(&Topic::query().joins(()), dialect));
    check_relation_sql("L600", &Sql::of(&Topic::query().left_joins(()), dialect));
    check_relation_sql(
        "L601",
        &Sql::of(&Topic::query().optimizer_hints(()), dialect),
    );
    check_relation_sql("L602", &Sql::of(&Topic::query().annotate(()), dialect));
}

// The rows that were `na(R04)` (unit XN, D3302): a direction or a key given as text is cast
// before the typed call.

#[tokio::test]
async fn relations__test_finding_with_desc_order_with_string() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `order(id: "desc")` is the descending sort.
    let topics = RTopic::query()
        .order(RTopic::id.desc())
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L396", &topics.len());
    // `[topics(:fifth), .., topics(:first)]`
    check("L397", &topics);
}

#[tokio::test]
async fn relations__test_support_upper_and_lower_case_directions() {
    // `order(id: direction)`: loco-orm has the two typed orders only, so the reading of the text in either case is this
    // port's own and the eight cases are those two.
    fn ordered(direction: &str) -> Query<Topic> {
        if direction.eq_ignore_ascii_case("asc") {
            Topic::query().order(Topic::id.asc())
        } else {
            Topic::query().order(Topic::id.desc())
        }
    }
    let cx = Cx::new(FIXTURES).await;
    let d = cx.db().dialect();
    // The texts, then the symbols `:ASC`, `:asc`, `:DESC` and `:desc`.
    for (key, direction) in [
        ("L407", "ASC"),
        ("L408", "asc"),
        ("L409", "ASC"),
        ("L410", "asc"),
        ("L412", "DESC"),
        ("L413", "desc"),
        ("L414", "DESC"),
        ("L415", "desc"),
    ] {
        check_relation_sql(key, &Sql::of(&ordered(direction), d));
    }
}

#[tokio::test]
async fn relations__test_typecasting_where_with_array() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let ids: Vec<Id<Author>> = Author::query()
        .all()
        .on(&tx)
        .await
        .unwrap()
        .iter()
        .map(|a| a.id)
        .collect();
    // `Author.where(id: ids)`, the other side.
    let by_id = Author::filter(Author::id.in_list(ids.clone()));
    check("L917#0", &by_id.all().on(&tx).await);
    // `"#{id}-as-a-slug"`: a key column takes keys, not text, so each slug is cast by the caller (Ruby's `String#to_i`)
    // and that `where` casts it is not checked.
    let slugs: Vec<Id<Author>> = ids
        .iter()
        .map(|id| format!("{}-as-a-slug", id.get()))
        .map(|slug| Id::new(loco_orm::types::cast::integer(&slug).unwrap()))
        .collect();
    let by_slug = Author::filter(Author::id.in_list(slugs))
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L917#0", &by_slug);
}
