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

    /// `scope :written_before, ->(time) { where("written_on < ?", time) if time }`.
    fn written_before(q: Query<Topic>, time: Option<NaiveDateTime>) -> Query<Topic> {
        q.scope_opt(|q| Some(q.filter(Topic::written_on.lt(time?))))
    }

    /// `assert_not_empty relation`: the oracle records the relation's text; the verdict is its own.
    async fn not_empty<M: Model>(key: &str, q: Query<M>, tx: &Transaction<'_>) {
        check_relation_sql(key, &Sql::of(&q, tx.dialect()));
        let empty = q.is_empty().on(tx).await.unwrap();
        check_held(&format!("{key}#0"), &["refute_empty"], !empty);
    }

    /// A scope that counts the relation it is called on and answers it: `stats[:count] = count; self`.
    async fn count_into(
        q: Query<Topic>,
        stats: &mut Option<i64>,
        tx: &Transaction<'_>,
    ) -> Query<Topic> {
        *stats = Some(q.clone().count().on(tx).await.unwrap());
        q
    }

    #[tokio::test]
    async fn scoping__named_scoping__test_calling_merge_at_first_in_scope() {
        // `scope :calling_merge_at_first_in_scope, Proc.new { merge(Topic.replied) }`.
        fn calling_merge_at_first_in_scope(q: Query<Topic>) -> Query<Topic> {
            q.merge(replied(base()))
        }
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let merged = calling_merge_at_first_in_scope(base()).order(Topic::id.asc());
        check("L55#0", &merged.all().on(&tx).await.unwrap());
        let replied = replied(base()).order(Topic::id.asc());
        check("L55#0", &replied.all().on(&tx).await.unwrap());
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
        not_empty("L43", base(), &tx).await;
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
        // `scope :true, -> { where(approved: true) }` and `scope :false, -> { where(approved: false) }`.
        fn r#true(q: Query<Topic>) -> Query<Topic> {
            q.filter(Topic::approved.eq(true))
        }
        fn r#false(q: Query<Topic>) -> Query<Topic> {
            q.filter(Topic::approved.eq(false))
        }
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let yes = r#true(base()).load().on(&tx).await.unwrap();
        check(
            "L68",
            &yes.records().iter().all(|t| t.approved == Some(true)),
        );
        let no = r#false(base()).load().on(&tx).await.unwrap();
        check("L69", &no.none_of(|t| t.approved == Some(true)));
    }

    #[tokio::test]
    async fn scoping__named_scoping__test_scopes_with_options_limit_finds_to_those_matching_the_criteria_specified(
    ) {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        // `Topic.all.merge!(where: { approved: true })`.
        let merged = || {
            base()
                .merge(Topic::filter(Topic::approved.eq(true)))
                .order(Topic::id.asc())
        };
        check("L79", &merged().all().on(&tx).await.unwrap());
        let merged = merged().all().on(&tx).await.unwrap();
        let scoped = approved(base()).order(Topic::id.asc());
        check("L81#0", &Rel("Topic", &merged));
        check("L81#0", &Rel("Topic", &scoped.all().on(&tx).await.unwrap()));
        let by_hand = Topic::filter(Topic::approved.eq(true)).count();
        check("L82#0", &by_hand.on(&tx).await.unwrap());
        check("L82#0", &approved(base()).count().on(&tx).await.unwrap());
    }

    #[tokio::test]
    async fn scoping__named_scoping__test_scopes_with_string_name_can_be_composed() {
        // `scope "approved_as_string", -> { where(approved: true) }`.
        fn approved_as_string(q: Query<Topic>) -> Query<Topic> {
            q.filter(Topic::approved.eq(true))
        }
        let cx = Cx::new(FIXTURES).await;
        let d = cx.db().dialect();
        let by_name = Sql::of(&approved(replied(base())), d);
        let by_text = Sql::of(&approved_as_string(replied(base())), d);
        // The recorded text stands for both: the plain relation cannot match it.
        let both = if by_name.statements == by_text.statements && by_name.binds == by_text.binds {
            by_text
        } else {
            Sql::of(&base(), d)
        };
        check_relation_sql("L88", &both);
    }

    #[tokio::test]
    async fn scoping__named_scoping__test_scopes_are_composable() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        // `Topic.all.merge!(where: ..)` beside the scope, then what the two arrays have in common
        // beside the two scopes chained.
        let merged = |q: Query<Topic>| base().merge(q).order(Topic::id.asc()).all();
        let by_approved = merged(Topic::filter(Topic::approved.eq(true)))
            .on(&tx)
            .await
            .unwrap();
        check("L92#0", &Rel("Topic", &by_approved));
        let scoped = approved(base()).order(Topic::id.asc()).all();
        check("L92#0", &Rel("Topic", &scoped.on(&tx).await.unwrap()));
        let by_replied = merged(Topic::filter(loco_orm::raw::condition("replies_count > 0")))
            .on(&tx)
            .await
            .unwrap();
        check("L93#0", &Rel("Topic", &by_replied));
        let scoped = replied(base()).order(Topic::id.asc()).all();
        check("L93#0", &Rel("Topic", &scoped.on(&tx).await.unwrap()));
        check("L94", &(by_approved == by_replied));
        let both: Vec<Topic> = by_approved
            .iter()
            .filter(|t| by_replied.contains(t))
            .cloned()
            .collect();
        check("L95", &both);
        let chained = replied(approved(base())).order(Topic::id.asc()).all();
        check("L97#0", &Rel("Topic", &both));
        check("L97#0", &Rel("Topic", &chained.on(&tx).await.unwrap()));
    }

    #[tokio::test]
    async fn scoping__named_scoping__test_procedural_scopes() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let third = Topic::query().find(3).on(&tx).await.unwrap().written_on;
        let second = Topic::query().find(2).on(&tx).await.unwrap().written_on;
        // `Topic.where("written_on < ?", topics(:third).written_on)`, and the second's.
        let by_hand =
            |time: Option<NaiveDateTime>| Topic::filter(Topic::written_on.lt(time.unwrap()));
        let sql = |q: &Query<Topic>| Sql::of(q, cx.db().dialect());
        let differ = sql(&by_hand(second)).binds != sql(&by_hand(third)).binds;
        check_relation_sql("L103", &sql(&by_hand(if differ { third } else { second })));
        // The scope.
        check_relation_sql("L105", &sql(&written_before(base(), third)));
        check_relation_sql("L106", &sql(&written_before(base(), second)));
    }

    #[tokio::test]
    async fn scoping__named_scoping__test_positional_scope_method() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        // `scope :scope_stats, -> stats { stats[:count] = count; self }`.
        let mut stats = None;
        let topics = count_into(base(), &mut stats, &tx).await;
        check("L119#0", &topics.count().on(&tx).await.unwrap());
        check("L119#0", &stats);
    }

    #[tokio::test]
    async fn scoping__named_scoping__test_positional_klass_method() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        // `def self.klass_stats(stats); stats[:count] = count; self; end`.
        let mut stats = None;
        let topics = count_into(base(), &mut stats, &tx).await;
        check("L126#0", &topics.count().on(&tx).await.unwrap());
        check("L126#0", &stats);
    }

    #[tokio::test]
    async fn scoping__named_scoping__test_scope_with_object() {
        // `scope :with_object, Class.new(Struct.new(:klass)) { def call; klass.where(approved: true) end }`.
        struct WithObject;
        impl WithObject {
            fn call(&self, q: Query<Topic>) -> Query<Topic> {
                q.filter(Topic::approved.eq(true))
            }
        }
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let objects = WithObject.call(base()).all().on(&tx).await.unwrap();
        check("L131", &objects.len());
        check("L132", &objects.iter().all(|t| t.approved == Some(true)));
    }

    #[tokio::test]
    async fn scoping__named_scoping__test_scope_with_kwargs() {
        // `scope :with_kwargs, ->(approved: false) { where(approved: approved) }`.
        fn with_kwargs(q: Query<Topic>, approved: Option<bool>) -> Query<Topic> {
            q.filter(Topic::approved.eq(approved.unwrap_or(false)))
        }
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let topics = with_kwargs(base(), Some(true)).all().on(&tx).await;
        let topics = topics.unwrap();
        check("L138", &topics.len());
        check("L139", &topics.iter().all(|t| t.approved == Some(true)));
        // No arguments.
        let topics = with_kwargs(base(), None).all().on(&tx).await.unwrap();
        check("L143", &topics.len());
        check("L144", &!topics.iter().any(|t| t.approved == Some(true)));
    }

    #[tokio::test]
    async fn scoping__named_scoping__test_has_many_associations_have_access_to_scopes() {
        // `scope :containing_the_letter_a, -> { where("body LIKE '%a%'") }`.
        fn containing_the_letter_a(q: Query<RPost>) -> Query<RPost> {
            q.filter(RPost::body.like("%a%"))
        }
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
        let lettered = containing_the_letter_a(RPost::query());
        let every = lettered.clone().all().on(&tx).await.unwrap();
        check("L148", &(every != davids).then_some(Rel("Post", &davids)));
        not_empty("L149", lettered, &tx).await;
        // `expected`: the posts of both lists.
        let mut both: Vec<RPost> = davids.into_iter().filter(|p| every.contains(p)).collect();
        both.sort_by_key(|p| p.id);
        let mut posts = containing_the_letter_a(david.related(RAuthor::posts))
            .all()
            .on(&tx)
            .await
            .unwrap();
        posts.sort_by_key(|p| p.id);
        check("L152#0", &both);
        check("L152#0", &posts);
    }

    #[tokio::test]
    async fn scoping__named_scoping__test_has_many_through_associations_have_access_to_scopes() {
        // `scope :containing_the_letter_e, -> { where("comments.body LIKE '%e%'") }`.
        fn containing_the_letter_e(q: Query<RComment>) -> Query<RComment> {
            q.filter(RComment::body.like("%e%"))
        }
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let david = RAuthor::query().find(1).on(&tx).await.unwrap();
        let davids = david.related(RAuthor::comments).all().on(&tx).await;
        let davids = davids.unwrap();
        let lettered = containing_the_letter_e(RComment::query());
        let every = lettered.clone().all().on(&tx).await.unwrap();
        // The recorded value is `david.comments` (11 rows): the oracle marks the volatile `updated_at`
        // of the first ten records only, so the lists are compared here.
        check_held("L161", &["refute_equal"], every != davids);
        not_empty("L162", lettered, &tx).await;
        let mut both: Vec<RComment> = davids.into_iter().filter(|c| every.contains(c)).collect();
        both.sort_by_key(|c| c.id);
        let mut comments = containing_the_letter_e(david.related(RAuthor::comments))
            .all()
            .on(&tx)
            .await
            .unwrap();
        comments.sort_by_key(|c| c.id);
        check("L165#0", &both);
        check("L165#0", &comments);
    }

    #[tokio::test]
    async fn scoping__named_scoping__test_scopes_honor_current_scopes_from_when_defined() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let david = RAuthor::query().find(1).on(&tx).await.unwrap();
        let ranked = |q: Query<RPost>| RPost::limit_by(RPost::ranked_by_comments(q), 5);
        // `def self.top(limit) ranked_by_comments.limit_by(limit) end`.
        let top = |q: Query<RPost>| ranked(q);
        let davids = || david.related(RAuthor::posts);
        not_empty("L169", ranked(RPost::query()), &tx).await;
        not_empty("L170", ranked(davids()), &tx).await;
        let every = ranked(RPost::query()).all().on(&tx).await.unwrap();
        let mine = ranked(davids()).all().on(&tx).await.unwrap();
        check("L171", &(every != mine).then_some(Rel("Post", &mine)));
        let every = top(RPost::query()).all().on(&tx).await.unwrap();
        let mut mine = top(davids()).all().on(&tx).await.unwrap();
        check("L172", &(every != mine).then_some(Rel("Post", &mine)));
        mine.sort_by_key(|p| p.id);
        check("L174", &mine);
        check_relation_sql("L175", &Sql::of(&top(RPost::query()), cx.db().dialect()));
    }

    #[tokio::test]
    async fn scoping__named_scoping__test_active_records_have_scope_named_all() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        not_empty("L202", Topic::query(), &tx).await;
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
        let tx = cx.tx().await;
        let scope = base().filter(Topic::content.like("%Have%"));
        not_empty("L209", scope.clone(), &tx).await;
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
        // `any?` is `!empty?`.
        check("L262", &!Topic::query().is_empty().on(&tx).await.unwrap());
        let every = Topic::query().all_rows();
        every.delete_all().on(&tx).await.unwrap();
        check("L264", &Topic::query().is_empty().on(&tx).await.unwrap());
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
        // `scope :jamises, -> { where(name: "Jamis") }`.
        fn jamises(q: Query<Developer>) -> Query<Developer> {
            q.filter(Developer::name.eq("Jamis"))
        }
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let by_name = Developer::filter(Developer::name.eq("Jamis")).all();
        check("L425#0", &Set(&by_name.on(&tx).await.unwrap()));
        let jamises = jamises(Developer::query()).select(Developer::id);
        let nested = Developer::filter(Developer::id.in_query(jamises)).all();
        check("L425#0", &Set(&nested.on(&tx).await.unwrap()));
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
        // `scope :with_special_comments, -> { joins(:comments).where(comments: { type: "SpecialComment" }) }`,
        // and the same for "VerySpecialComment": the two joins
        // are one, so the second scope adds its condition.
        let with_comments = |kind: &'static str| {
            RPost::query()
                .joins(RPost::comments)
                .filter(RComment::type_.eq(kind))
        };
        let none = with_comments("SpecialComment").filter(RComment::type_.eq("VerySpecialComment"));
        check("L474", &none.all().on(&tx).await.unwrap());
        // `scope :with_post, ->(post_id) { joins(:comments).where(comments: { post_id: post_id }) }`.
        let of_post = with_comments("SpecialComment").filter(RComment::post_id.eq(Id::new(4)));
        let mut posts = of_post.all().on(&tx).await.unwrap();
        posts.dedup();
        check("L477", &posts);
    }

    #[tokio::test]
    async fn scoping__named_scoping__test_class_method_in_scope() {
        // `scope :ordered, -> { Reply.order(:id) }` answers a relation of its own, not the one it is
        // called on: every reply, whatever its parent and approval.
        fn ordered(_replies: Query<Topic>) -> Query<Topic> {
            Topic::query()
                .filter(Topic::type_.is_not_null())
                .order(Topic::id.asc())
        }
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        // `topics(:first).approved_replies`.
        let first = Topic::query().find(1).on(&tx).await.unwrap();
        let key = i32::try_from(*first.id.get()).unwrap();
        let approved_replies = approved(base())
            .filter(Topic::type_.is_not_null())
            .filter(Topic::parent_id.eq(key));
        let replies = ordered(approved_replies).all().on(&tx).await.unwrap();
        check("L481", &Rel("Reply", &replies));
    }

    #[tokio::test]
    async fn scoping__named_scoping__test_chaining_doesnt_leak_conditions_to_another_scopes() {
        // `scope :has_children, -> { where(id: Topic.children.select(:parent_id)) }`, and `children`
        // is `where.not(parent_id: nil)`.
        fn has_children(q: Query<Topic>) -> Query<Topic> {
            let children = Topic::filter(Topic::parent_id.is_not_null());
            // `parent_id` is a 32-bit column, the key a 64-bit one.
            let parent_id = loco_orm::sql::raw_expr::<i64>("\"topics\".\"parent_id\"");
            q.filter(Topic::id.raw().in_query(children.select(parent_id)))
        }
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let (rows, sql) = capture(has_children(rejected(base())).all().on(&tx)).await;
        // One statement: `has_children` is a subquery.
        let one = sql.statements.len() == 1;
        check("L486", &one.then_some(rows.unwrap()));
    }

    #[tokio::test]
    async fn scoping__named_scoping__test_nested_scoping() {
        // `def self.nested_scoping(scope) scope.base end`, and `scope :base, -> { all }`: the
        // argument's relation, not the receiver's.
        fn nested_scoping(_receiver: Query<Topic>, scope: Query<Topic>) -> Query<Topic> {
            scope
        }
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let expected = approved(base().filter(Topic::type_.eq("Reply"))).order(Topic::id.asc());
        let nested = nested_scoping(rejected(base()), expected.clone());
        check(
            "L491#0",
            &Rel("Reply", &expected.all().on(&tx).await.unwrap()),
        );
        check(
            "L491#0",
            &Rel("Reply", &nested.all().on(&tx).await.unwrap()),
        );
    }

    #[tokio::test]
    async fn scoping__named_scoping__test_scopes_batch_finders() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        check("L495", &approved(base()).count().on(&tx).await.unwrap());
        // `assert_predicate t, :approved?` for each topic, inside the counted block.
        let seen = std::cell::RefCell::new(Vec::new());
        let see = |t: &Topic| seen.borrow_mut().push(t.approved == Some(true));
        let (done, sql) = Box::pin(capture(
            approved(base())
                .batch_size(1)
                .find_each(|t| {
                    see(&t);
                    async { Ok(()) }
                })
                .on(&tx),
        ))
        .await;
        done.unwrap();
        let all = seen.take();
        let four = all.len() == 4 && all.iter().all(|approved| *approved);
        check("L497", &four.then_some(sql.statements.len()));
        let (done, sql) = Box::pin(capture(
            approved(base())
                .batch_size(2)
                .find_in_batches(|group| {
                    group.iter().for_each(see);
                    async { Ok(()) }
                })
                .on(&tx),
        ))
        .await;
        done.unwrap();
        let all = seen.take();
        let four = all.len() == 4 && all.iter().all(|approved| *approved);
        check("L501", &four.then_some(sql.statements.len()));
    }

    #[tokio::test]
    async fn scoping__named_scoping__test_table_names_for_chaining_scopes_with_and_without_table_name_included(
    ) {
        // `scope :for_first_post, -> { where(post_id: 1) }`.
        fn for_first_post(q: Query<RComment>) -> Query<RComment> {
            q.filter(RComment::post_id.eq(Id::new(1)))
        }
        // `scope :for_first_author, -> { joins(:post).where("posts.author_id" => 1) }`.
        macro_rules! for_first_author {
            ($q:expr) => {
                $q.joins(RComment::post)
                    .filter(RPost::author_id.eq(Id::new(1)))
            };
        }
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let rows = for_first_author!(for_first_post(RComment::query()));
        let rows = rows.order(RComment::id.asc()).all().on(&tx).await;
        check("L509", &rows.unwrap());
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
        let now = chrono::Utc::now().naive_utc();
        let topics = written_before(replied(by_lifo(approved(base()))), Some(now));
        let (rows, sql) = capture(topics.all().on(&tx)).await;
        rows.unwrap();
        check("L530", &sql.statements.len());
    }

    #[tokio::test]
    async fn scoping__named_scoping__test_scopes_to_get_newest() {
        // `scope :newest, -> { order("id desc").first }` on the comments of a post.
        async fn newest(post: &RPost, tx: &Transaction<'_>) -> Option<RComment> {
            post.related(RPost::comments)
                .order(RComment::id.desc())
                .first()
                .on(tx)
                .await
                .unwrap()
        }
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let post = RPost::query().find(1).on(&tx).await.unwrap();
        let old_last_comment = newest(&post, &tx).await;
        let new_comment = post
            .assoc(RPost::comments)
            .create(RComment::new().set(RComment::body, "My new comment"))
            .on(&tx)
            .await
            .unwrap();
        let found = newest(&post, &tx).await;
        check("L566", &found.filter(|c| *c == new_comment));
        let found = newest(&post, &tx).await;
        check("L567", &(found != old_last_comment).then_some(found));
    }
}

/// `Post.joins(join).joins(join).where("posts.id = 1").size`: the same join text twice is one join (Rails `joins_values |= args`).
#[tokio::test]
async fn scoping__named_scoping__test_chaining_with_duplicate_joins() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let join = "INNER JOIN comments ON comments.post_id = posts.id";
    let post = welcome(&tx).await;
    let own = post.related(q2::Post::comments).size().on(&tx).await;
    let joined =
        q2::Post::query()
            .joins_sql(join)
            .joins_sql(join)
            .filter(loco_orm::raw::condition(&format!(
                "posts.id = {}",
                post.id.get()
            )));
    check("L451#0", &own.unwrap());
    check("L451#0", &joined.size().on(&tx).await.unwrap());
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
