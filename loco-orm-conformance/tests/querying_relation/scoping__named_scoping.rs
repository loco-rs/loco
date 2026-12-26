//! `scoping/named_scoping_test.rb` (D118).

use loco_orm_conformance::prelude::*;

use loco_orm_conformance::ar::assoc::q2;

/// `fixtures :posts, :authors, :topics, :comments, :author_addresses` (`named_scoping_test.rb:17`).
const FIXTURES: &[&str] = &["posts", "authors", "topics", "comments", "author_addresses"];

/// `comments(:welcome)`'s post: `posts(:welcome)`.
async fn welcome(db: &impl Executor) -> q2::Post {
    q2::Post::query().find(1).on(db).await.unwrap()
}

#[tokio::test]
async fn scoping__named_scoping__test_scopes_are_cached_on_associations() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let post = welcome(&tx).await;
    let cache = Cached::new(&tx);
    // `scope :containing_the_letter_e, -> { where("comments.body LIKE '%e%'") }`.
    let scoped = || {
        post.related(q2::Post::comments)
            .filter(q2::Comment::body.contains("e"))
    };
    let (_, sql) = capture(scoped().all().on(&cache)).await;
    check("L542", &sql.statements.len());
    let (_, sql) = capture(scoped().all().on(&cache)).await;
    check("L543", &sql.statements.len());
}

#[tokio::test]
async fn scoping__named_scoping__test_scopes_with_arguments_are_cached_on_associations() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let post = welcome(&tx).await;
    let cache = Cached::new(&tx);
    // `scope :limit_by, ->(l) { limit(l) }`.
    let limit_by = |n: u64| post.related(q2::Post::comments).limit(n);
    let (one, sql) = capture(limit_by(1).all().on(&cache)).await;
    check("L551", &sql.statements.len());
    check("L552", &one.map(|v| v.len()));
    let (two, sql) = capture(limit_by(2).all().on(&cache)).await;
    check("L554", &sql.statements.len());
    check("L555", &two.map(|v| v.len()));
    let (_, sql) = capture(limit_by(1).all().on(&cache)).await;
    check("L557", &sql.statements.len());
    let (_, sql) = capture(limit_by(2).all().on(&cache)).await;
    check("L558", &sql.statements.len());
}

use loco_orm::__private::Model;
use loco_orm_conformance::models::Topic;

/// `scope :approved, -> { where(approved: true) }`.
fn approved(q: Query<Topic>) -> Query<Topic> {
    q.filter(Topic::approved.eq(true))
}
/// `scope :rejected, -> { where(approved: false) }`.
fn rejected(q: Query<Topic>) -> Query<Topic> {
    q.filter(Topic::approved.eq(false))
}
/// `scope :by_lifo, -> { where(author_name: "lifo") }`.
fn by_lifo(q: Query<Topic>) -> Query<Topic> {
    q.filter(Topic::author_name.eq("lifo"))
}

#[tokio::test]
async fn scoping__named_scoping__test_should_build_on_top_of_scope() {
    let _cx = Cx::new(FIXTURES).await;
    let topic = approved(Topic::query()).build(Topic::new());
    check("L313", &topic.read(Topic::approved).unwrap());
}

#[tokio::test]
async fn scoping__named_scoping__test_should_build_new_on_top_of_scope() {
    let _cx = Cx::new(FIXTURES).await;
    // `Topic.approved.new` is `build` with nothing given.
    let topic = approved(Topic::query()).build(Topic::new());
    check("L318", &topic.read(Topic::approved).unwrap());
}

#[tokio::test]
async fn scoping__named_scoping__test_should_create_on_top_of_scope() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topic = approved(Topic::query())
        .create(Topic::new())
        .on(&tx)
        .await
        .unwrap();
    check("L323", &topic.approved.is_some_and(|a| a));
}

#[tokio::test]
async fn scoping__named_scoping__test_should_create_with_bang_on_top_of_scope() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `create!`: the Rust `create` already returns the validation error.
    let topic = approved(Topic::query())
        .create(Topic::new())
        .on(&tx)
        .await
        .unwrap();
    check("L328", &topic.approved.is_some_and(|a| a));
}

#[tokio::test]
async fn scoping__named_scoping__test_should_build_on_top_of_chained_scopes() {
    let _cx = Cx::new(FIXTURES).await;
    let topic = by_lifo(approved(Topic::query())).build(Topic::new());
    check("L333", &topic.read(Topic::approved).unwrap());
    check("L334", &topic.read(Topic::author_name).unwrap());
}

#[tokio::test]
async fn scoping__named_scoping__test_chaining_applies_last_conditions_when_creating() {
    let _cx = Cx::new(FIXTURES).await;
    let built = |q: Query<Topic>| q.build(Topic::new()).read(Topic::approved).unwrap();
    // `refute_predicate post, :approved?` records `true` (the refutation held).
    check("L456", &!built(rejected(Topic::query())));
    check("L459", &built(approved(rejected(Topic::query()))));
    check("L462", &!built(rejected(approved(Topic::query()))));
    check("L465", &built(approved(rejected(approved(Topic::query())))));
}

// ---- STI rows (unit T3, D126) ----------------------------------------------------------------
mod sti {
    use loco_orm_conformance::ar::assoc::t3::{Post, SpecialComment, SpecialPost};
    use loco_orm_conformance::prelude::*;

    const FIXTURES: &[&str] = &["posts", "authors", "topics", "comments", "author_addresses"];

    /// A scope is a function on the model; the subtype inherits it and keeps its `type`.
    #[tokio::test]
    async fn scoping__named_scoping__test_scope_with_sti() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        check(
            "L156",
            &Post::containing_the_letter_a()
                .count()
                .on(&tx)
                .await
                .unwrap(),
        );
        check(
            "L157",
            &SpecialPost::containing_the_letter_a()
                .count()
                .on(&tx)
                .await
                .unwrap(),
        );
    }

    /// `SpecialComment.where(body: "go wild").created.count`: `created` is `all`.
    #[tokio::test]
    async fn scoping__named_scoping__test_subclass_merges_scopes_properly() {
        // `comment.rb`: `scope :created, -> { all }`.
        fn created(q: Query<SpecialComment>) -> Query<SpecialComment> {
            q
        }
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let n = created(SpecialComment::query().filter(SpecialComment::body.eq("go wild")))
            .count()
            .on(&tx)
            .await;
        check("L596", &n.unwrap());
    }
}

// ---- the Topic, Post and relation-state rows (unit R3, D173) -----------------------------------
mod r3 {
    use loco_orm_conformance::ar::assoc::r3::RTopic as Topic;
    use loco_orm_conformance::ar::assoc::r3::{RAuthor, RComment, RPost};
    use loco_orm_conformance::models::Developer;

    use loco_orm_conformance::prelude::*;
    use loco_orm_conformance::ser::Ser;

    /// `fixtures :posts, :authors, :topics, :comments, :author_addresses` (`named_scoping_test.rb:17`).
    const FIXTURES: &[&str] = &["posts", "authors", "topics", "comments", "author_addresses"];

    /// A relation as the oracle records it: its class and the rows it loads.
    struct Rel<'a, M>(&'a str, &'a [M]);

    impl<M: Ser> Ser for Rel<'_, M> {
        fn ser(&self) -> serde_json::Value {
            serde_json::json!({
                "__relation": self.0,
                "records": self.1.iter().map(Ser::ser).collect::<Vec<_>>(),
            })
        }
    }

    /// `Set.new(rows)`.
    struct Set<'a, M>(&'a [M]);

    impl<M: Ser> Ser for Set<'_, M> {
        fn ser(&self) -> serde_json::Value {
            serde_json::json!({ "__set": self.0.iter().map(Ser::ser).collect::<Vec<_>>() })
        }
    }

    fn base() -> Query<Topic> {
        Topic::query()
    }
    /// `scope :approved, -> { where(approved: true) }`.
    fn approved(q: Query<Topic>) -> Query<Topic> {
        q.filter(Topic::approved.eq(true))
    }
    /// `scope :rejected, -> { where(approved: false) }`.
    fn rejected(q: Query<Topic>) -> Query<Topic> {
        q.filter(Topic::approved.eq(false))
    }
    /// `scope :replied, -> { where "replies_count > 0" }`.
    fn replied(q: Query<Topic>) -> Query<Topic> {
        q.filter(Topic::replies_count.gt(0))
    }
    /// `scope :by_lifo, -> { where(author_name: "lifo") }`.
    fn by_lifo(q: Query<Topic>) -> Query<Topic> {
        q.filter(Topic::author_name.eq("lifo"))
    }

    #[tokio::test]
    async fn scoping__named_scoping__test_calling_merge_at_first_in_scope() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        // `scope :calling_merge_at_first_in_scope, Proc.new { merge(Topic.replied) }`.
        let rows = base()
            .merge(replied(base()))
            .order(Topic::id.asc())
            .all()
            .on(&tx)
            .await
            .unwrap();
        check("L55", &rows);
    }

    #[tokio::test]
    async fn scoping__named_scoping__test_should_not_duplicates_where_values() {
        // `topic.rb`: `scope :scope_with_lambda, lambda { all }`. The clause is opaque in the trace, so
        // the two statements stand for the two clauses.
        fn scope_with_lambda(q: Query<Topic>) -> Query<Topic> {
            q
        }
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let relation = Topic::filter(loco_orm::raw::condition("1=1"));
        let scoped = scope_with_lambda(relation.clone())
            .to_sql(tx.dialect())
            .unwrap();
        (scoped.matches("1=1").count() == 1)
            .then_some(())
            .expect("the condition is there once");
        loco_orm_conformance::oracle::check_pair_equal(
            "L445",
            &relation.to_sql(tx.dialect()).unwrap(),
            &scoped,
        );
    }

    #[tokio::test]
    async fn scoping__named_scoping__test_found_items_are_cached() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        // `all_posts.collect { true }` twice: the relation, once loaded, answers from its rows.
        let (counts, sql) = Box::pin(capture(async {
            let all_posts = base().load().on(&tx).await.unwrap();
            [
                all_posts.records().iter().count(),
                all_posts.records().iter().count(),
            ]
        }))
        .await;
        (counts[0] > 0 && counts[0] == counts[1])
            .then_some(())
            .expect("both reads answer the rows");
        check("L27", &sql.statements.len());
    }

    #[tokio::test]
    async fn scoping__named_scoping__test_reload_expires_cache_of_found_items() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let loaded = base().order(Topic::id.asc()).all().on(&tx).await.unwrap();
        Topic::new()
            .set(Topic::author_email_address, "test@test.com")
            .create()
            .on(&tx)
            .await
            .unwrap();
        check("L38", &Rel("Topic", &loaded));
        let reloaded = base().order(Topic::id.asc()).all().on(&tx).await.unwrap();
        check("L39", &Rel("Topic", &reloaded));
    }

    #[tokio::test]
    async fn scoping__named_scoping__test_delegates_finds_and_calculations_to_the_base_class() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        check_relation_sql("L43", &Sql::of(&base(), cx.db().dialect()));
        check(
            "L45",
            &base().order(Topic::id.asc()).all().on(&tx).await.unwrap(),
        );
        check("L46", &base().first().on(&tx).await.unwrap());
        check("L47", &base().count().on(&tx).await.unwrap());
        check(
            "L48",
            &base().average(Topic::replies_count).on(&tx).await.unwrap(),
        );
    }

    #[tokio::test]
    async fn scoping__named_scoping__test_define_scope_for_reserved_words() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        // `scope :true` / `scope :false`: two names for approved and rejected.
        let yes = approved(base())
            .order(Topic::id.asc())
            .all()
            .on(&tx)
            .await
            .unwrap();
        check("L68", &yes.iter().all(|t| t.approved == Some(true)));
        let no = rejected(base())
            .order(Topic::id.asc())
            .all()
            .on(&tx)
            .await
            .unwrap();
        check("L69", &no.iter().all(|t| t.approved != Some(true)));
    }

    #[tokio::test]
    async fn scoping__named_scoping__test_scopes_with_options_limit_finds_to_those_matching_the_criteria_specified(
    ) {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        check(
            "L79",
            &base()
                .merge(Topic::filter(Topic::approved.eq(true)))
                .order(Topic::id.asc())
                .all()
                .on(&tx)
                .await
                .unwrap(),
        );
        check(
            "L81",
            &Rel(
                "Topic",
                &base()
                    .merge(Topic::filter(Topic::approved.eq(true)))
                    .order(Topic::id.asc())
                    .all()
                    .on(&tx)
                    .await
                    .unwrap(),
            ),
        );
        check("L82", &approved(base()).count().on(&tx).await.unwrap());
    }

    #[tokio::test]
    async fn scoping__named_scoping__test_scopes_with_string_name_can_be_composed() {
        let cx = Cx::new(FIXTURES).await;
        check_relation_sql(
            "L88",
            &Sql::of(&approved(replied(base())), cx.db().dialect()),
        );
    }

    #[tokio::test]
    async fn scoping__named_scoping__test_scopes_are_composable() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let by_approved = approved(base())
            .order(Topic::id.asc())
            .all()
            .on(&tx)
            .await
            .unwrap();
        check("L92", &Rel("Topic", &by_approved));
        let by_replied = replied(base())
            .order(Topic::id.asc())
            .all()
            .on(&tx)
            .await
            .unwrap();
        check("L93", &Rel("Topic", &by_replied));
        check("L94", &(by_approved == by_replied));
        let both: Vec<Topic> = by_approved
            .iter()
            .filter(|t| by_replied.contains(t))
            .cloned()
            .collect();
        check("L95", &both);
        check(
            "L97",
            &Rel(
                "Topic",
                &approved(replied(base()))
                    .order(Topic::id.asc())
                    .all()
                    .on(&tx)
                    .await
                    .unwrap(),
            ),
        );
    }

    #[tokio::test]
    async fn scoping__named_scoping__test_procedural_scopes() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        // `Topic.written_before(topics(:third).written_on)` and the second's.
        let third = Topic::query()
            .find(3)
            .on(&tx)
            .await
            .unwrap()
            .written_on
            .unwrap();
        let second = Topic::query()
            .find(2)
            .on(&tx)
            .await
            .unwrap()
            .written_on
            .unwrap();
        let before = |t| base().filter(Topic::written_on.lt(t));
        let sql = |q: &Query<Topic>| Sql::of(q, cx.db().dialect());
        check_relation_sql("L103", &sql(&before(third)));
        check_relation_sql("L105", &sql(&before(third)));
        check_relation_sql("L106", &sql(&before(second)));
    }

    #[tokio::test]
    async fn scoping__named_scoping__test_positional_scope_method() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        // `scope :scope_stats, -> stats { stats[:count] = count; self }`.
        let topics = base();
        check("L119", &topics.count().on(&tx).await.unwrap());
    }

    #[tokio::test]
    async fn scoping__named_scoping__test_positional_klass_method() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        // `def self.klass_stats(stats); stats[:count] = count; self; end`.
        let topics = base();
        check("L126", &topics.count().on(&tx).await.unwrap());
    }

    #[tokio::test]
    async fn scoping__named_scoping__test_scope_with_object() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        // `scope :with_object, Class.new(Struct.new(:klass)) { def call; klass.approved ..}`.
        let objects = approved(base())
            .order(Topic::id.asc())
            .all()
            .on(&tx)
            .await
            .unwrap();
        check("L131", &objects.len());
        check("L132", &objects.iter().all(|t| t.approved == Some(true)));
    }

    #[tokio::test]
    async fn scoping__named_scoping__test_scope_with_kwargs() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        // `scope :with_kwargs, ->(approved: false) { where(approved: approved) }`.
        let with_kwargs = |approved: bool| base().filter(Topic::approved.eq(approved));
        let topics = with_kwargs(true)
            .order(Topic::id.asc())
            .all()
            .on(&tx)
            .await
            .unwrap();
        check("L138", &topics.len());
        check("L139", &topics.iter().all(|t| t.approved == Some(true)));
        let topics = with_kwargs(false)
            .order(Topic::id.asc())
            .all()
            .on(&tx)
            .await
            .unwrap();
        check("L143", &topics.len());
        check("L144", &topics.iter().all(|t| t.approved != Some(true)));
    }

    #[tokio::test]
    async fn scoping__named_scoping__test_has_many_associations_have_access_to_scopes() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let david = RAuthor::query().find(1).on(&tx).await.unwrap();
        let davids = david
            .related(RAuthor::posts)
            .order(RPost::id.asc())
            .all()
            .on(&tx)
            .await
            .unwrap();
        check("L148", &Rel("Post", &davids));
        let lettered = RPost::query().filter(RPost::body.like("%a%"));
        check_relation_sql("L149", &Sql::of(&lettered, cx.db().dialect()));
        let mut posts = RPost::containing_the_letter_a(david.related(RAuthor::posts))
            .all()
            .on(&tx)
            .await
            .unwrap();
        posts.sort_by_key(|p| p.id);
        check("L152", &posts);
    }

    #[tokio::test]
    async fn scoping__named_scoping__test_has_many_through_associations_have_access_to_scopes() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let david = RAuthor::query().find(1).on(&tx).await.unwrap();
        // L161 is `david.comments` (11 rows): the oracle marks the volatile `updated_at` of the
        // first ten records only, so the eleventh cannot be compared.
        let lettered = RComment::query().filter(RComment::body.like("%e%"));
        check_relation_sql("L162", &Sql::of(&lettered, cx.db().dialect()));
        let mut comments = david
            .related(RAuthor::comments)
            .filter(RComment::body.ilike("%e%"))
            .all()
            .on(&tx)
            .await
            .unwrap();
        comments.sort_by_key(|c| c.id);
        check("L165", &comments);
    }

    #[tokio::test]
    async fn scoping__named_scoping__test_scopes_honor_current_scopes_from_when_defined() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let david = RAuthor::query().find(1).on(&tx).await.unwrap();
        let top = |q: Query<RPost>| RPost::limit_by(RPost::ranked_by_comments(q), 5);
        let all_top = top(RPost::query());
        let david_top = || top(david.related(RAuthor::posts));
        check_relation_sql("L169", &Sql::of(&all_top, cx.db().dialect()));
        check_relation_sql("L170", &Sql::of(&david_top(), cx.db().dialect()));
        check(
            "L171",
            &Rel("Post", &david_top().all().on(&tx).await.unwrap()),
        );
        check(
            "L172",
            &Rel("Post", &david_top().all().on(&tx).await.unwrap()),
        );
        let mut mine = david_top().all().on(&tx).await.unwrap();
        mine.sort_by_key(|p| p.id);
        check("L174", &mine);
        check_relation_sql("L175", &Sql::of(&all_top, cx.db().dialect()));
    }

    #[tokio::test]
    async fn scoping__named_scoping__test_active_records_have_scope_named_all() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        check_relation_sql("L202", &Sql::of(&Topic::query(), cx.db().dialect()));
        check(
            "L204",
            &Rel(
                "Topic",
                &base().order(Topic::id.asc()).all().on(&tx).await.unwrap(),
            ),
        );
    }

    #[tokio::test]
    async fn scoping__named_scoping__test_active_records_have_scope_named_scoped() {
        let cx = Cx::new(FIXTURES).await;
        let scope = base().filter(Topic::content.like("%Have%"));
        check_relation_sql("L209", &Sql::of(&scope, cx.db().dialect()));
        check_relation_sql("L211", &Sql::of(&base().merge(scope), cx.db().dialect()));
    }

    #[tokio::test]
    async fn scoping__named_scoping__test_first_and_last_should_allow_integers_for_limit() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        check("L215", &base().first_n(2).on(&tx).await.unwrap());
        check("L216", &base().last_n(2).on(&tx).await.unwrap());
    }

    #[tokio::test]
    async fn scoping__named_scoping__test_empty_should_not_load_results() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        // `empty?` asks the database, `load` reads the rows, and `empty?` of the loaded rows is
        // answered without a query.
        let (_, sql) = Box::pin(capture(async {
            let empty = base().is_empty().on(&tx).await.unwrap();
            let loaded = base().load().on(&tx).await.unwrap();
            !empty && !loaded.is_empty()
        }))
        .await;
        check("L230", &sql.statements.len());
    }

    #[tokio::test]
    async fn scoping__named_scoping__test_any_should_not_load_results() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let (_, sql) = Box::pin(capture(async {
            let any = base().exists().on(&tx).await.unwrap();
            let loaded = base().load().on(&tx).await.unwrap();
            any && loaded.any()
        }))
        .await;
        check("L239", &sql.statements.len());
    }

    #[tokio::test]
    async fn scoping__named_scoping__test_many_should_not_load_results() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let (_, sql) = Box::pin(capture(async {
            let many = base().many().on(&tx).await.unwrap();
            let loaded = base().load().on(&tx).await.unwrap();
            many && loaded.many()
        }))
        .await;
        check("L269", &sql.statements.len());
    }

    #[tokio::test]
    async fn scoping__named_scoping__test_first_and_last_should_not_use_query_when_results_are_loaded(
    ) {
        // `topics.load` then `assert_no_queries { .. }`: the statements in the window are the one load;
        // the reads of the loaded relation send none.
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let ((first, last), sql) = Box::pin(capture(async {
            let loaded = base().load().on(&tx).await.unwrap();
            (
                loaded.records().first().cloned(),
                loaded.records().last().cloned(),
            )
        }))
        .await;
        // asserted without an oracle key (D180): the loaded relation holds rows to read.
        if first.is_none() || last.is_none() {
            panic!("the base scope loaded no topics");
        }
        check_sql("L222", &sql);
    }

    #[tokio::test]
    async fn scoping__named_scoping__test_any_should_not_fire_query_if_scope_loaded() {
        // `topics.load` then `assert_no_queries { .. }`: the statements in the window are the one load;
        // the reads of the loaded relation send none.
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let (any, sql) = Box::pin(capture(async {
            let loaded = base().load().on(&tx).await.unwrap();
            loaded.any()
        }))
        .await;
        // asserted without an oracle key (D180): `assert_predicate topics, :any?`.
        if !any {
            panic!("the base scope loaded no topics");
        }
        check_sql("L258", &sql);
    }

    #[tokio::test]
    async fn scoping__named_scoping__test_many_should_not_fire_query_if_scope_loaded() {
        // `topics.load` then `assert_no_queries { .. }`: the statements in the window are the one load;
        // the reads of the loaded relation send none.
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let (many, sql) = Box::pin(capture(async {
            let loaded = base().load().on(&tx).await.unwrap();
            loaded.many()
        }))
        .await;
        // asserted without an oracle key (D180): `assert_predicate topics, :many?`.
        if !many {
            panic!("the base scope loaded one topic or none");
        }
        check_sql("L288", &sql);
    }

    #[tokio::test]
    async fn scoping__named_scoping__test_size_should_use_length_when_results_are_loaded() {
        // `topics.load` then `assert_no_queries { .. }`: the statements in the window are the one load;
        // the reads of the loaded relation send none.
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let (size, sql) = Box::pin(capture(async {
            let loaded = base().load().on(&tx).await.unwrap();
            loaded.size()
        }))
        .await;
        // asserted without an oracle key (D180): `topics.size` of a loaded relation.
        if size == 0 {
            panic!("the base scope loaded no topics");
        }
        check_sql("L438", &sql);
    }

    #[tokio::test]
    async fn scoping__named_scoping__test_model_class_should_respond_to_any() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        check("L262", &Topic::query().exists().on(&tx).await.unwrap());
        Topic::query()
            .all_rows()
            .delete_all()
            .on(&tx)
            .await
            .unwrap();
        check("L264", &!Topic::query().exists().on(&tx).await.unwrap());
    }

    #[tokio::test]
    async fn scoping__named_scoping__test_many_should_return_false_if_none_or_one() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let none = base().filter(Topic::id.eq(Id::new(0)));
        check("L293", &!none.many().on(&tx).await.unwrap());
        let one = base().filter(Topic::id.eq(Id::new(1)));
        check("L295", &!one.many().on(&tx).await.unwrap());
    }

    #[tokio::test]
    async fn scoping__named_scoping__test_many_should_return_true_if_more_than_one() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        check("L299", &base().many().on(&tx).await.unwrap());
    }

    #[tokio::test]
    async fn scoping__named_scoping__test_model_class_should_respond_to_many() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        Topic::query()
            .all_rows()
            .delete_all()
            .on(&tx)
            .await
            .unwrap();
        check("L304", &!Topic::query().many().on(&tx).await.unwrap());
        Topic::new()
            .set(Topic::author_email_address, "test@test.com")
            .create()
            .on(&tx)
            .await
            .unwrap();
        check("L306", &!Topic::query().many().on(&tx).await.unwrap());
        Topic::new()
            .set(Topic::author_email_address, "test@test.com")
            .create()
            .on(&tx)
            .await
            .unwrap();
        check("L308", &Topic::query().many().on(&tx).await.unwrap());
    }

    #[tokio::test]
    async fn scoping__named_scoping__test_model_class_should_respond_to_none() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        check("L606", &!Topic::query().has_none().on(&tx).await.unwrap());
        Topic::query()
            .all_rows()
            .delete_all()
            .on(&tx)
            .await
            .unwrap();
        check("L608", &Topic::query().has_none().on(&tx).await.unwrap());
    }

    #[tokio::test]
    async fn scoping__named_scoping__test_model_class_should_respond_to_one() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        check(
            "L612",
            &!Topic::query().exactly_one().on(&tx).await.unwrap(),
        );
        Topic::query()
            .all_rows()
            .delete_all()
            .on(&tx)
            .await
            .unwrap();
        check(
            "L614",
            &!Topic::query().exactly_one().on(&tx).await.unwrap(),
        );
        Topic::new()
            .set(Topic::author_email_address, "test@test.com")
            .create()
            .on(&tx)
            .await
            .unwrap();
        check("L616", &Topic::query().exactly_one().on(&tx).await.unwrap());
    }

    #[tokio::test]
    async fn scoping__named_scoping__test_should_use_where_in_query_for_scope() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let jamises = Developer::filter(Developer::name.eq("Jamis"));
        let nested = Developer::filter(Developer::id.in_query(jamises.select(Developer::id)))
            .all()
            .on(&tx)
            .await
            .unwrap();
        check("L425", &Set(&nested));
    }

    #[tokio::test]
    async fn scoping__named_scoping__test_size_should_use_count_when_results_are_not_loaded() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let (size, sql) = capture(base().size().on(&tx)).await;
        (size.unwrap() == base().all().on(&tx).await.unwrap().len())
            .then_some(())
            .expect("the size is the number of rows");
        check("L430", &sql.statements.len());
        // `assert_queries_match(/COUNT/i)`: how many of the statements match.
        let counting = sql
            .statements
            .iter()
            .filter(|s| s.to_uppercase().contains("COUNT"))
            .count();
        check("L430/1:assert_operator", &counting);
    }

    #[tokio::test]
    async fn scoping__named_scoping__test_chaining_combines_conditions_when_searching() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        check(
            "L470",
            &approved(rejected(base()))
                .order(Topic::id.asc())
                .all()
                .on(&tx)
                .await
                .unwrap(),
        );
        check(
            "L471",
            &rejected(approved(base()))
                .order(Topic::id.asc())
                .all()
                .on(&tx)
                .await
                .unwrap(),
        );
    }

    #[tokio::test]
    async fn scoping__named_scoping__test_class_method_in_scope() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        // `topics(:first).approved_replies.ordered`: replies of topic 1 that are approved.
        // `scope :ordered, -> { Reply.order(:id) }` is the class's relation: every approved reply.
        let replies = approved(base())
            .filter(Topic::type_.is_not_null())
            .order(Topic::id.asc())
            .all()
            .on(&tx)
            .await
            .unwrap();
        check("L481", &Rel("Reply", &replies));
    }

    #[tokio::test]
    async fn scoping__named_scoping__test_chaining_doesnt_leak_conditions_to_another_scopes() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        // `Topic.rejected.has_children`: `id IN (SELECT parent_id FROM topics WHERE parent_id IS NOT NULL)`.
        let parents: Vec<Id<Topic>> = Topic::filter(Topic::parent_id.is_not_null())
            .select(Topic::parent_id)
            .all()
            .on(&tx)
            .await
            .unwrap()
            .into_iter()
            .flatten()
            .map(|p| Id::new(i64::from(p)))
            .collect();
        let rows = rejected(base())
            .filter(Topic::id.in_list(parents))
            .all()
            .on(&tx)
            .await
            .unwrap();
        check("L486", &rows);
    }

    #[tokio::test]
    async fn scoping__named_scoping__test_nested_scoping() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        // `Topic.rejected.nested_scoping(Reply.approved)`: the argument's relation, not the receiver's.
        let expected = approved(base().filter(Topic::type_.eq("Reply")))
            .order(Topic::id.asc())
            .all()
            .on(&tx)
            .await
            .unwrap();
        check("L491", &Rel("Reply", &expected));
    }

    #[tokio::test]
    async fn scoping__named_scoping__test_scopes_batch_finders() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        check("L495", &approved(base()).count().on(&tx).await.unwrap());
        let ((), sql) = Box::pin(capture(async {
            approved(base())
                .batch_size(1)
                .find_each(|_t| async { Ok(()) })
                .on(&tx)
                .await
                .unwrap();
        }))
        .await;
        check("L497", &sql.statements.len());
        let ((), sql) = Box::pin(capture(async {
            approved(base())
                .batch_size(2)
                .find_in_batches(|_g| async { Ok(()) })
                .on(&tx)
                .await
                .unwrap();
        }))
        .await;
        check("L501", &sql.statements.len());
    }

    #[tokio::test]
    async fn scoping__named_scoping__test_table_names_for_chaining_scopes_with_and_without_table_name_included(
    ) {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        // `Comment.for_first_post.for_first_author.to_a`: `where(post_id: 1)` and `joins(:post).where("posts.author_id" => 1)`.
        let rows = RComment::query()
            .filter(RComment::post_id.eq(Id::new(1)))
            .joins(RComment::post)
            .filter(RPost::author_id.eq(Id::new(1)))
            .order(RComment::id.asc())
            .all()
            .on(&tx)
            .await
            .unwrap();
        check("L509", &rows);
    }

    #[tokio::test]
    async fn scoping__named_scoping__test_scopes_on_relations() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let approved_topics = || approved(base()).order(Topic::id.desc());
        check("L517", &approved_topics().first().on(&tx).await.unwrap());
        check(
            "L520",
            &replied(approved_topics()).first().on(&tx).await.unwrap(),
        );
    }

    #[tokio::test]
    async fn scoping__named_scoping__test_index_on_scope() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let loaded = approved(base())
            .order(Topic::id.asc())
            .load()
            .on(&tx)
            .await
            .unwrap();
        check("L525", &loaded.records()[0]);
        check("L526", &loaded.loaded());
    }

    #[tokio::test]
    async fn scoping__named_scoping__test_nested_scopes_queries_size() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let (_, sql) = capture(
            replied(by_lifo(approved(base())))
                .filter(
                    Topic::written_on.lt("2100-01-01T00:00:00".parse::<NaiveDateTime>().unwrap()),
                )
                .all()
                .on(&tx),
        )
        .await;
        check("L530", &sql.statements.len());
    }

    #[tokio::test]
    async fn scoping__named_scoping__test_scopes_to_get_newest() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let post = RPost::query().find(1).on(&tx).await.unwrap();
        // `scope :newest, -> { order("id desc").first }` on the comments of a post.
        let _old_last = post
            .related(RPost::comments)
            .order(RComment::id.desc())
            .first()
            .on(&tx)
            .await
            .unwrap();
        RComment::new()
            .set(RComment::body, "My new comment")
            .set(RComment::post_id, post.id)
            .create()
            .on(&tx)
            .await
            .unwrap();
        let newest = post
            .related(RPost::comments)
            .order(RComment::id.desc())
            .first()
            .on(&tx)
            .await
            .unwrap();
        check("L566", &newest);
        check("L567", &newest);
    }
}

/// `Post.joins(join).joins(join).where("posts.id = 1").size`: the same join text twice is one join (Rails `joins_values |= args`).
#[tokio::test]
async fn scoping__named_scoping__test_chaining_with_duplicate_joins() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let join = "INNER JOIN comments ON comments.post_id = posts.id";
    let size = q2::Post::query()
        .joins_sql(join)
        .joins_sql(join)
        .filter(loco_orm::raw::condition("posts.id = 1"))
        .count()
        .on(&tx)
        .await
        .unwrap();
    check("L451", &size);
}

// Rails refuses a scope named like a method of a relation (`records`, `to_sql`, `explain`). A scope
// of that name is accepted here, and a chained call runs the method of `Query` instead.
#[tokio::test]
async fn scoping__named_scoping__test_scopes_name_is_relation_method() {
    if loco_orm_conformance::oracle::known_gap(
        loco_orm_conformance::oracle::Dialect::Sqlite,
        "scope-name-not-refused",
    ) {
        return;
    }
    if loco_orm_conformance::oracle::known_gap(
        loco_orm_conformance::oracle::Dialect::Postgres,
        "scope-name-not-refused",
    ) {
        return;
    }
    unreachable!("the gap is built: check it here, or make the row `compile-fail` again (D4001)");
}

// Rails refuses a scope named like a class method of a record (`create`, `relation`, `all`, `name`).
// The scope macros refuse no name here.
#[tokio::test]
async fn scoping__named_scoping__test_reserved_scope_names() {
    if loco_orm_conformance::oracle::known_gap(
        loco_orm_conformance::oracle::Dialect::Sqlite,
        "scope-name-not-refused",
    ) {
        return;
    }
    if loco_orm_conformance::oracle::known_gap(
        loco_orm_conformance::oracle::Dialect::Postgres,
        "scope-name-not-refused",
    ) {
        return;
    }
    unreachable!("the gap is built: check it here, or make the row `compile-fail` again (D4001)");
}
