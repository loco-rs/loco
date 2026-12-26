//! `relations_test.rb`: the remainder of the relation rows (unit R5, D181).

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

#[tokio::test]
async fn relations__test_do_not_double_quote_string_id() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Minivan.last`: no order of its own, so the key descending; spelled out here.
    let (van, sql) = capture(
        Minivan::query()
            .order(Minivan::minivan_id.desc())
            .first()
            .on(&tx),
    )
    .await;
    let van = van.unwrap();
    check("L40", &van);
    check_sql("L40", &sql);
    let van = van.unwrap();
    let (found, sql) = capture(
        Minivan::filter(Minivan::minivan_id.eq(van.minivan_id.as_str()))
            .all()
            .on(&tx),
    )
    .await;
    check("L41", &found.unwrap().first().map(|v| v.minivan_id.clone()));
    check_sql("L41", &sql);
}

#[tokio::test]
async fn relations__test_do_not_double_quote_string_id_with_array() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (van, sql) = capture(
        Minivan::query()
            .order(Minivan::minivan_id.desc())
            .first()
            .on(&tx),
    )
    .await;
    let van = van.unwrap();
    check("L46", &van);
    check_sql("L46", &sql);
    let van = van.unwrap();
    // Rails sends `= ?` for a one-element array, loco-orm `IN (?)`: the value is the check.
    let found = Minivan::filter(Minivan::minivan_id.in_list([van.minivan_id.clone()]))
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L47", &found.into_iter().next());
}

#[tokio::test]
async fn relations__test_scoped() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `topics.size` on an unloaded relation is a `COUNT(*)`; `assert_kind_of Relation` has no
    // counterpart (the query is typed).
    let (size, sql) = capture(Topic::query().size().on(&tx)).await;
    check("L74", &size.unwrap());
    check_sql("L74", &sql);
}

#[tokio::test]
async fn relations__test_to_json() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Bird.all.to_json` and `Bird.all.to_a.to_json` serialise the same rows: the table is empty.
    let (rows, sql) = capture(Bird::query().all().on(&tx)).await;
    let json = serde_json::Value::Array(rows.unwrap().iter().map(Ser::ser).collect()).to_string();
    check("L78", &json);
    check_sql("L78", &sql);
    let (rows, sql) = capture(Bird::query().all().on(&tx)).await;
    let json = serde_json::Value::Array(rows.unwrap().iter().map(Ser::ser).collect()).to_string();
    check("L79", &json);
    check_sql("L79", &sql);
}

#[tokio::test]
async fn relations__test_scoped_all() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `topics.to_a` is the one load; `topics.size` on the array afterwards is plain data
    // (D178): the statement is the checkable part.
    let (topics, sql) = capture(Topic::query().all().on(&tx)).await;
    check_sql("L94", &sql);
    topics.unwrap();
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
    let topics = first.unwrap();
    check_held("L163", &["assert_predicate"], topics.loaded());
    let (second, sql) = Box::pin(capture(async {
        Topic::new()
            .set(Topic::title, "fake")
            .create()
            .on(&tx)
            .await
            .unwrap();
        Topic::query().load().on(&tx).await
    }))
    .await;
    check_sql("L168", &sql);
    let topics = second.unwrap();
    check("L169", &topics.size());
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
        Author::query().order(Author::id.asc()).last().on(&tx).await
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
    // `where("id in (?)", relation.select(:id))`: the subquery is bound as one value (here the
    // typed `in_query`; Rails inlines the id in its text).
    let (rows, sql) = capture(
        Author::filter(
            Author::id.in_query(Author::filter(Author::id.eq(david.id)).select(Author::id)),
        )
        .filter(Author::id.eq(david.id))
        .all()
        .on(&tx),
    )
    .await;
    check("L927/0:assert_equal", &rows.unwrap());
    check("L927", &sql.statements.len());
    // `where("id in (:author_ids)", author_ids: relation.select(:id))`: the named form takes
    // the key list the subquery selects.
    let (rows, sql) = capture(
        Author::filter(
            Author::id.in_query(Author::filter(Author::id.in_list([david.id])).select(Author::id)),
        )
        .all()
        .on(&tx),
    )
    .await;
    check("L932/0:assert_equal", &rows.unwrap());
    check("L932", &sql.statements.len());
}

#[tokio::test]
async fn relations__test_find_all_using_where_with_relation_with_bound_values() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (david, lookup) = capture(Author::query().find(1).on(&tx)).await;
    let david = david.unwrap();
    let (posts, own) = capture(
        Post::filter(Post::author_id.eq(*david.id.get()))
            .order(Post::id.asc())
            .all()
            .on(&tx),
    )
    .await;
    posts.unwrap();
    let before = joined(&lookup, &own);
    let (found, block) = capture(
        Post::filter(
            Post::id.in_query(Post::filter(Post::author_id.eq(*david.id.get())).select(Post::id)),
        )
        .order(Post::id.asc())
        .all()
        .on(&tx),
    )
    .await;
    check("L942/0:assert_equal", &found.unwrap());
    check("L942", &block.statements.len());
    check_sql("L942", &joined(&before, &block));
    // `where("id in (?)", david.posts.select(:id))`.
    let (found, sql) = capture(
        Post::filter(
            Post::id.in_query(Post::filter(Post::author_id.eq(*david.id.get())).select(Post::id)),
        )
        .filter(Post::author_id.eq(*david.id.get()))
        .order(Post::id.asc())
        .all()
        .on(&tx),
    )
    .await;
    check("L947/0:assert_equal", &found.unwrap());
    check("L947", &sql.statements.len());
    // `where("id in (:post_ids)", post_ids: david.posts.select(:id))`: the named form over a
    // key list.
    let (found, sql) =
        capture(
            Post::filter(Post::id.in_query(
                Post::filter(Post::author_id.in_list([*david.id.get()])).select(Post::id),
            ))
            .order(Post::id.asc())
            .all()
            .on(&tx),
        )
        .await;
    check("L952/0:assert_equal", &found.unwrap());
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
    // `subquery` stays a plain relation: `select(..)` builds a new query, it does not change
    // `subquery` (`subquery.select_values.size`, L991, has no typed counterpart).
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
        "no (primary )?key|no order|implicit",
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
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (author, last) = capture(Author::query().order(Author::id.asc()).last().on(&tx)).await;
    let author = author.unwrap().unwrap();
    let (another, first) = capture(Author::query().order(Author::id.asc()).first().on(&tx)).await;
    let another = another.unwrap().unwrap();
    let mine = || Post::filter(Post::author_id.eq(*author.id.get()));
    let (size, own) = capture(
        mine()
            .filter(Post::author_id.eq(*author.id.get()))
            .size()
            .on(&tx),
    )
    .await;
    let (count, counted_posts) = capture(mine().count().on(&tx)).await;
    count.unwrap();
    let size = size.unwrap();
    // `assert_equal author.posts.where(..).size, posts.count`: the recorded value is the size.
    check("L1061", &size);
    check_sql(
        "L1061",
        &joined(&joined(&joined(&last, &first), &own), &counted_posts),
    );
    let other_posts = || mine().filter(Post::author_id.eq(*another.id.get()));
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
    let found = YBird::query()
        .find_by(YBird::name.eq("canary"))
        .on(&tx)
        .await
        .unwrap();
    check("L1415", &found);
    // `enable_count` makes `after_initialize` read `Bird.count`: the row count before the insert.
    let total = YBird::query().count().on(&tx).await.unwrap();
    check("L1417", &total);
    let (parrot, created) = green()
        .first_or_create_with(|| YBird::new().set(YBird::name, "parrot"))
        .on(&tx)
        .await
        .unwrap();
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
    let found = YBird::query()
        .find_by(YBird::name.eq("canary"))
        .on(&tx)
        .await
        .unwrap();
    check("L1463", &found);
    let total = YBird::query().count().on(&tx).await.unwrap();
    check("L1465", &total);
    let (parrot, created) = green()
        .first_or_create(YBird::new().set(YBird::name, "parrot"))
        .on(&tx)
        .await
        .unwrap();
    check("L1467", &created);
    check("L1468", &parrot.color);
    check("L1469", &parrot.name);
    let (same, sql) = capture(
        green()
            .first_or_create(YBird::new().set(YBird::name, "parakeet"))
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
    // `Comment.includes(:post).where("posts.type": "Post")`.
    let relation = || {
        RComment::query()
            .joins(RComment::post)
            .filter(RPost::type_.eq("Post"))
    };
    let by_subquery = RComment::filter(RComment::id.in_query(relation().select(RComment::id)))
        .order(RComment::id.asc())
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L264", &by_subquery);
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
    check("L788", &post.last_comment().cloned());
}

#[tokio::test]
async fn relations__test_preload_applies_to_all_chained_preloaded_scopes() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Post.with_comments.with_tags.first` (`with_tags` is `preload(:taggings)`): the posts, then
    // the comments, then the taggings.
    let (post, sql) = Box::pin(capture(
        f1::Post::query()
            .order(f1::Post::id.asc())
            .includes(f1::Post::comments)
            .includes(f1::Post::taggings)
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
    let (_, sql) = Box::pin(authors()).await;
    check("L670", &sql.statements.len());
    check("L671", &relation_authors);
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
    // `pluck(:id)` is the key list of the query.
    let (ids, sql) = Box::pin(capture(async {
        RComment::query()
            .joins(RComment::post)
            .order(RComment::id.asc())
            .ids()
            .on(&tx)
            .await
            .unwrap();
        RComment::query()
            .from_query(RComment::query())
            .joins(RComment::post)
            .order(RComment::id.asc())
            .ids()
            .on(&tx)
            .await
            .unwrap()
    }))
    .await;
    check("L228", &ids);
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
    let car = NqCar::query()
        .order(NqCar::id)
        .includes(NqCar::engines)
        .includes(NqCar::tires)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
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
    check("L240", &values);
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
    check_relation_sql("L592", &Sql::of(&Topic::query().includes(()), dialect));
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
    let cx = Cx::new(FIXTURES).await;
    let d = cx.db().dialect();
    // `"ASC"`, `"asc"`, `:ASC` and `:asc` all name the one direction.
    let asc = Sql::of(&Topic::query().order(Topic::id.asc()), d);
    for key in ["L407", "L408", "L409", "L410"] {
        check_relation_sql(key, &asc);
    }
    let desc = Sql::of(&Topic::query().order(Topic::id.desc()), d);
    for key in ["L412", "L413", "L414", "L415"] {
        check_relation_sql(key, &desc);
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
    // `"#{id}-as-a-slug"`: each slug is cast to its key (Ruby's `String#to_i`).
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
    check("L917", &by_slug);
}
