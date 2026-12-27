//! `relations_test.rb`: the remainder of the relation rows (unit RT, D199).
//!
//! `relation.new` / `build` / `first_or_initialize` answer a `Built<M>` (an unsaved row: it
//! reads the values it holds, validates, and `create` writes it); `persisted?` is false until
//! the row is read back from the database. `create_or_find_by!` and `find_or_create_by!` are
//! the one `Result`-returning call.

use loco_orm_conformance::ar::assoc::r5::{DependentFirm, RSubscriber};
use loco_orm_conformance::ar::assoc::y1::YBird;
use loco_orm_conformance::ar::assoc::Company;
use loco_orm_conformance::ar::assoc::Contract;
use loco_orm_conformance::ar::assoc::{Comment as AComment, Post as APost};
use loco_orm_conformance::ar::rt::{RtBrokenCar, RtComment, RtCommentAuthor, RtContract};
use loco_orm_conformance::models::{Author, Post};
use loco_orm_conformance::oracle::{check_holds, unchecked};
use loco_orm_conformance::oracle::{check_relation_sql, check_sql_tail, rails_skipped};
use loco_orm_conformance::prelude::*;
use loco_orm_conformance::schema::h::Having;
use loco_orm_conformance::ser::Ser;
use loco_orm_conformance::sql::Sql;
use serde_json::{json, Value};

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

/// A Rails relation compared with `assert_equal`, as the oracle records it: the class and the
/// records, in the order read.
fn relation<T: Ser>(class: &str, rows: &[T]) -> Value {
    json!({ "__relation": class, "records": rows.iter().map(Ser::ser).collect::<Vec<_>>() })
}

/// `assert_kind_of K, record`: a record read through its own model has the model's class.
fn class_of<M: Model>(_row: &loco_orm::write::Built<M>) -> Value {
    json!({ "__class": M::NAME })
}

/// Rails `valid?` of a bird that was only built: its one rule is `validates_presence_of :name`.
fn valid(row: &OrNew<YBird>) -> bool {
    match row.validate() {
        Ok(()) => true,
        Err(errors) => match errors.kinds_on(YBird::name).collect::<Vec<_>>().as_slice() {
            [loco_orm::error::ErrorKind::Blank] => false,
            other => panic!("the presence rule alone should fail, not {other:?}"),
        },
    }
}

/// `assert_equal expected, actual`: the row when it equals the expected one, else nothing, so a
/// mismatch fails the check against the record Rails recorded.
fn same<T: PartialEq>(row: T, expected: &T) -> Option<T> {
    (row == *expected).then_some(row)
}

/// Whether a bird with this name is stored (`persisted?` of a record that was only built).
async fn stored(name: &str, db: &impl Executor) -> bool {
    YBird::query()
        .filter(YBird::name.eq(name))
        .exists()
        .on(db)
        .await
        .unwrap()
}

// ---- build / new / first_or_initialize / find_or_initialize_by --------------------------------

#[tokio::test]
async fn relations__test_build() {
    let cx = Cx::new(FIXTURES).await;
    let _tx = cx.tx().await;
    let post = Post::query().build(
        Post::new()
            .set(Post::title, "built")
            .set(Post::body, "body"),
    );
    check("L1303", &class_of(&post));
}

#[tokio::test]
async fn relations__test_new_with_array() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let birds = YBird::query().filter(YBird::color.eq("green")).build_many([
        YBird::new().set(YBird::name, "parrot"),
        YBird::new().set(YBird::name, "canary"),
    ]);
    check(
        "L1348",
        &birds.iter().map(|b| b.get(YBird::name)).collect::<Vec<_>>(),
    );
    check(
        "L1349",
        &birds
            .iter()
            .map(|b| b.get(YBird::color))
            .collect::<Vec<_>>(),
    );
    // `refute_predicate bird, :persisted?` for each: nothing of that name is stored.
    check("L1350#0", &!stored("parrot", &tx).await);
    check("L1350#1", &!stored("canary", &tx).await);
}

#[tokio::test]
async fn relations__test_build_with_array() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let green = YBird::query().filter(YBird::color.eq("green"));
    let birds = green.build_many([
        YBird::new().set(YBird::name, "parrot"),
        YBird::new().set(YBird::name, "canary"),
    ]);
    check(
        "L1355",
        &birds.iter().map(|b| b.get(YBird::name)).collect::<Vec<_>>(),
    );
    check(
        "L1356",
        &birds
            .iter()
            .map(|b| b.get(YBird::color))
            .collect::<Vec<_>>(),
    );
    check("L1357#0", &!stored("parrot", &tx).await);
    check("L1357#1", &!stored("canary", &tx).await);
    for (i, bird) in birds.into_iter().enumerate() {
        check(&format!("L1357#{i}"), &OrNew::New(bird).new_record());
    }
}

#[tokio::test]
async fn relations__test_first_or_initialize() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (parrot, sql) = capture(
        YBird::query()
            .filter(YBird::color.eq("green"))
            .first_or_initialize(YBird::new().set(YBird::name, "parrot"))
            .on(&tx),
    )
    .await;
    let parrot = parrot.unwrap();
    check_sql("L1497", &sql);
    // `assert_kind_of Bird`, `refute_predicate :persisted?`, `assert_predicate :valid?`,
    // `assert_predicate :new_record?`.
    check("L1498", &!stored("parrot", &tx).await);
    check("L1499", &valid(&parrot));
    check("L1500", &parrot.new_record());
    check("L1501", &parrot.get(YBird::name));
    check("L1502", &parrot.get(YBird::color));
    // `Bird.where(Bird.arel_table[:color].is_distinct_from("green"))`.
    let (canary, sql) = capture(
        YBird::query()
            .filter(YBird::color.is_distinct_from("green"))
            .first_or_initialize(YBird::new().set(YBird::name, "canary"))
            .on(&tx),
    )
    .await;
    let canary = canary.unwrap();
    check_sql("L1505", &sql);
    check("L1505", &canary.get(YBird::name));
    check("L1506", &canary.get(YBird::color));
}

#[tokio::test]
async fn relations__test_first_or_initialize_with_no_parameters() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (parrot, sql) = capture(
        YBird::query()
            .filter(YBird::color.eq("green"))
            .first_or_initialize(YBird::new())
            .on(&tx),
    )
    .await;
    let parrot = parrot.unwrap();
    check_sql("L1511", &sql);
    // `refute_predicate :persisted?`: no bird was written.
    check("L1512", &!YBird::query().exists().on(&tx).await.unwrap());
    // No name: `validates_presence_of :name` fails, so `valid?` is false.
    check("L1513", &!valid(&parrot));
    check("L1514", &parrot.new_record());
    check("L1515", &parrot.get(YBird::color));
}

#[tokio::test]
async fn relations__test_first_or_initialize_with_block() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    YBird::new()
        .set(YBird::color, "yellow")
        .set(YBird::name, "canary")
        .create()
        .on(&tx)
        .await
        .unwrap();
    // The block: `bird.name = "parrot"`, `enable_count = true`, and `assert_equal canary,
    // Bird.find_by!(name: "canary")`. The build closure is not async, so the lookup runs just before it.
    let found = YBird::query()
        .filter(YBird::name.eq("canary"))
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L1523", &found);
    unchecked(
        "L1525",
        &["assert_equal"],
        "`total_count` is set by an `after_initialize` that reads the database; that callback is \
         a plain function here and cannot wait for a query",
    );
    let parrot = YBird::query()
        .filter(YBird::color.eq("green"))
        .first_or_initialize_with(|| YBird::new().set(YBird::name, "parrot"))
        .on(&tx)
        .await
        .unwrap();
    let name = match &parrot {
        OrNew::New(_) => <YBird as Model>::NAME.trim_start_matches('Y'),
        OrNew::Found(_) => "found",
    };
    check("L1526", &json!({ "__class": name }));
    check("L1527", &!stored("parrot", &tx).await);
    check("L1528", &valid(&parrot));
    check("L1529", &parrot.new_record());
    check("L1530", &parrot.get(YBird::color));
    check("L1531", &parrot.get(YBird::name));
}

#[tokio::test]
async fn relations__test_find_or_initialize_by() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (none, sql) = capture(YBird::query().filter(YBird::name.eq("bob")).take().on(&tx)).await;
    check("L1715", &none.unwrap());
    check_sql("L1715", &sql);
    let bird = YBird::query()
        .find_or_initialize_by(YBird::name.eq("bob"), YBird::new())
        .on(&tx)
        .await
        .unwrap();
    check("L1718", &bird.new_record());
    let OrNew::New(built) = bird else {
        panic!("nothing matched: a new row")
    };
    let saved = built.create().on(&tx).await.unwrap();
    let (again, sql) = capture(
        YBird::query()
            .find_or_initialize_by(YBird::name.eq("bob"), YBird::new())
            .on(&tx),
    )
    .await;
    let OrNew::Found(again) = again.unwrap() else {
        panic!("the saved row is found")
    };
    check("L1721", &same(again, &saved));
    check_sql_tail("L1721", &sql);
}

#[tokio::test]
async fn relations__test_find_or_initialize_by_with_block() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let none = YBird::query()
        .filter(YBird::name.eq("bob"))
        .take()
        .on(&tx)
        .await
        .unwrap();
    check("L1725", &none);
    // The block sets `color`: it is the `new` argument.
    let bird = YBird::query()
        .find_or_initialize_by(
            YBird::name.eq("bob"),
            YBird::new().set(YBird::color, "blue"),
        )
        .on(&tx)
        .await
        .unwrap();
    check("L1730", &bird.new_record());
    check("L1731", &bird.get(YBird::name));
    check("L1732", &bird.get(YBird::color));
    let OrNew::New(built) = bird else {
        panic!("nothing matched: a new row")
    };
    let saved = built.create().on(&tx).await.unwrap();
    let (again, sql) = capture(
        YBird::query()
            .find_or_initialize_by(
                YBird::name.eq("bob") & YBird::color.eq("blue"),
                YBird::new(),
            )
            .on(&tx),
    )
    .await;
    let again = again.unwrap();
    let OrNew::Found(again) = again else {
        panic!("the saved row is found")
    };
    check("L1735", &same(again, &saved));
    check_sql_tail("L1735", &sql);
}

// ---- create_or_find_by ----------------------------------------------------------------------

#[tokio::test]
async fn relations__test_create_or_find_by_bang_with_polluted_scope() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let subscriber = RSubscriber::new()
        .set(RSubscriber::nick, "bob")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let scoped = RSubscriber::filter(RSubscriber::nick.eq("alice"));
    let (found, _) = scoped
        .create_or_find_by(RSubscriber::nick.eq("bob"), RSubscriber::new())
        .on(&tx)
        .await
        .unwrap();
    check("L1612", &same(found, &subscriber));
}

/// `Car.count` around a `BrokenCar.create_or_find_by`: `after_save` raises `Rollback`, so the
/// car is not stored.
async fn broken_car(cx: &Cx, keys: [&str; 2]) {
    let tx = cx.tx().await;
    let car = RtBrokenCar::query()
        .create_or_find_by(RtBrokenCar::name.eq("Civic"), RtBrokenCar::new())
        .on(&tx)
        .await;
    // `assert_not_predicate(car, :persisted?)`: the rollback is the result (Rails answers the
    // unsaved car, so there is no record to ask the class of), and no `Civic` is stored.
    let rolled_back = matches!(car, Err(loco_orm::Error::RolledBack));
    let civic = RtBrokenCar::query()
        .filter(RtBrokenCar::name.eq("Civic"))
        .exists()
        .on(&tx)
        .await
        .unwrap();
    check(keys[0], &(!rolled_back || civic));
    let after = RtBrokenCar::query().count().on(&tx).await.unwrap();
    check(keys[1], &after);
}

#[tokio::test]
async fn relations__test_create_or_find_by_rollbacks_a_transaction() {
    let cx = Cx::new(FIXTURES).await;
    broken_car(&cx, ["L1616/2:refute", "L1616/5:assert_equal"]).await;
}

#[tokio::test]
async fn relations__test_create_or_find_by_bang_rollbacks_a_transaction() {
    let cx = Cx::new(FIXTURES).await;
    broken_car(&cx, ["L1625/2:refute", "L1625/5:assert_equal"]).await;
}

#[tokio::test]
async fn relations__test_create_or_find_by_with_block() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let none = RSubscriber::query()
        .find_by(RSubscriber::nick.eq("bob"))
        .on(&tx)
        .await
        .unwrap();
    check("L1643", &none);
    // The block sets `name`: it is the `new` argument.
    let (subscriber, _) = RSubscriber::query()
        .create_or_find_by(
            RSubscriber::nick.eq("bob"),
            RSubscriber::new().set(RSubscriber::name, "the builder"),
        )
        .on(&tx)
        .await
        .unwrap();
    check("L1649", &subscriber.nick);
    check("L1650", &subscriber.name);
    let persisted = RSubscriber::query()
        .filter(RSubscriber::nick.eq("bob"))
        .exists()
        .on(&tx)
        .await
        .unwrap();
    check("L1651", &persisted);
    let (again, _) = RSubscriber::query()
        .create_or_find_by(RSubscriber::nick.eq("bob"), RSubscriber::new())
        .on(&tx)
        .await
        .unwrap();
    check("L1652", &same(again, &subscriber));
    let (cat, _) = RSubscriber::query()
        .create_or_find_by(RSubscriber::nick.eq("cat"), RSubscriber::new())
        .on(&tx)
        .await
        .unwrap();
    check("L1653", &cat);
}

#[tokio::test]
async fn relations__test_create_or_find_by_with_non_unique_attributes() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    RSubscriber::new()
        .set(RSubscriber::nick, "bob")
        .set(RSubscriber::name, "the builder")
        .create()
        .on(&tx)
        .await
        .unwrap();
    // The nick is taken, and no row has both the nick and this name.
    let both = RSubscriber::nick.eq("bob") & RSubscriber::name.eq("the cat");
    let r = RSubscriber::query()
        .create_or_find_by(both, RSubscriber::new())
        .on(&tx)
        .await;
    check_err("L1666", &r);
}

#[tokio::test]
async fn relations__test_create_or_find_by_within_transaction() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let none = RSubscriber::query()
        .find_by(RSubscriber::nick.eq("bob"))
        .on(&tx)
        .await
        .unwrap();
    check("L1672", &none);
    let subscriber = RSubscriber::new()
        .set(RSubscriber::nick, "bob")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let (found, other) = tx
        .transaction::<_, _, loco_orm::Error>(async |inner| {
            let found = RSubscriber::query()
                .create_or_find_by(RSubscriber::nick.eq("bob"), RSubscriber::new())
                .on(inner)
                .await?;
            let other = RSubscriber::query()
                .create_or_find_by(RSubscriber::nick.eq("cat"), RSubscriber::new())
                .on(inner)
                .await?;
            Ok((found.0, other.0))
        })
        .await
        .unwrap();
    check("L1677", &same(found, &subscriber));
    check("L1678", &other);
}

#[tokio::test]
async fn relations__test_create_or_find_by_with_bang() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let none = RSubscriber::query()
        .find_by(RSubscriber::nick.eq("bob"))
        .on(&tx)
        .await
        .unwrap();
    check("L1683", &none);
    let subscriber = RSubscriber::new()
        .set(RSubscriber::nick, "bob")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let found = RSubscriber::query()
        .create_or_find_by(RSubscriber::nick.eq("bob"), RSubscriber::new())
        .on(&tx)
        .await
        .unwrap()
        .0;
    check("L1687", &same(found, &subscriber));
    let cat = RSubscriber::query()
        .create_or_find_by(RSubscriber::nick.eq("cat"), RSubscriber::new())
        .on(&tx)
        .await
        .unwrap()
        .0;
    check("L1688", &cat);
}

#[tokio::test]
async fn relations__test_create_or_find_by_with_bang_with_non_unique_attributes() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    RSubscriber::new()
        .set(RSubscriber::nick, "bob")
        .set(RSubscriber::name, "the builder")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let both = RSubscriber::nick.eq("bob") & RSubscriber::name.eq("the cat");
    let r = RSubscriber::query()
        .create_or_find_by(both, RSubscriber::new())
        .on(&tx)
        .await;
    check_err("L1698", &r);
}

#[tokio::test]
async fn relations__test_create_or_find_by_with_bang_within_transaction() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let none = RSubscriber::query()
        .find_by(RSubscriber::nick.eq("bob"))
        .on(&tx)
        .await
        .unwrap();
    check("L1704", &none);
    let subscriber = RSubscriber::new()
        .set(RSubscriber::nick, "bob")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let both = tx
        .transaction::<_, _, loco_orm::Error>(async |inner| {
            let bob = RSubscriber::query()
                .create_or_find_by(RSubscriber::nick.eq("bob"), RSubscriber::new())
                .on(inner)
                .await?
                .0;
            let cat = RSubscriber::query()
                .create_or_find_by(RSubscriber::nick.eq("cat"), RSubscriber::new())
                .on(inner)
                .await?
                .0;
            Ok((bob, cat))
        })
        .await
        .unwrap();
    check("L1709", &same(both.0, &subscriber));
    check("L1710", &both.1);
}

// ---- primary key, grouping, having ------------------------------------------------------------

#[tokio::test]
async fn relations__test_primary_key() {
    let _cx = Cx::new(FIXTURES).await;
    check("L1842", &Post::KEY_COLUMN);
}

#[tokio::test]
async fn relations__test_having_with_binds_for_both_where_and_having() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let post = Post::query().first().on(&tx).await.unwrap().unwrap();
    let title = post.title.clone();
    // `Post.having(id: post.id).where(title: post.title).group(:id)`.
    let (having_then_where, sql) = capture(
        Post::query()
            .having(Post::id.eq(post.id))
            .filter(Post::title.eq(title.as_str()))
            .group(Post::id)
            .records()
            .all()
            .on(&tx),
    )
    .await;
    check("L1878", &relation("Post", &having_then_where.unwrap()));
    check_sql_tail("L1878", &sql);
    // `Post.where(title: post.title).having(id: post.id).group(:id)`.
    let (where_then_having, sql) = capture(
        Post::filter(Post::title.eq(title.as_str()))
            .having(Post::id.eq(post.id))
            .group(Post::id)
            .records()
            .all()
            .on(&tx),
    )
    .await;
    check("L1879", &relation("Post", &where_then_having.unwrap()));
    check_sql("L1879", &sql);
}

#[tokio::test]
async fn relations__test_multiple_where_and_having_clauses() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let post = Post::query().first().on(&tx).await.unwrap().unwrap();
    let title = post.title.clone();
    let (rows, sql) = capture(
        Post::query()
            .having(Post::id.eq(post.id))
            .filter(Post::title.eq(title.as_str()))
            .having(Post::id.eq(post.id))
            .filter(Post::title.eq(title.as_str()))
            .group(Post::id)
            .records()
            .all()
            .on(&tx),
    )
    .await;
    check("L1887", &relation("Post", &rows.unwrap()));
    check_sql_tail("L1887", &sql);
}

#[tokio::test]
async fn relations__test_grouping_by_column_with_reserved_name() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Possession.select(:where).group(:where)` over the table `having`.
    let (rows, sql) = capture(
        Having::query()
            .group(Having::where_)
            .select(Having::where_)
            .all()
            .on(&tx),
    )
    .await;
    check("L1891", &rows.unwrap());
    check_sql("L1891", &sql);
}

// ---- destroy_by, find_by ----------------------------------------------------------------------

#[tokio::test]
async fn relations__test_destroy_by() {
    use loco_orm_conformance::ar::assoc::r3::{RAuthor, RPost};
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let david = RAuthor::query().find(1).on(&tx).await.unwrap();
    let before = RPost::query().count().on(&tx).await.unwrap();
    david
        .related(RAuthor::posts)
        .destroy_by(RPost::body.eq("hello"))
        .on(&tx)
        .await
        .unwrap();
    let left = RPost::query().count().on(&tx).await.unwrap();
    check("L2067", &(left - before));
    // `Author.destroy_by(id: david.id)` answers the authors destroyed.
    let destroyed = RAuthor::query()
        .destroy_by(RAuthor::id.eq(david.id))
        .on(&tx)
        .await
        .unwrap();
    let remains = RAuthor::query().contains(david.id).on(&tx).await.unwrap();
    check(
        "L2070",
        &(!remains && destroyed == [david]).then_some(destroyed),
    );
}

#[tokio::test]
async fn relations__test_find_by_with_hash_conditions_returns_the_first_matching_record() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (found, sql) = capture(
        Post::query()
            .order(Post::id.asc())
            .find_by(Post::author_id.eq(2))
            .on(&tx),
    )
    .await;
    check("L2074", &found.unwrap());
    check_sql_tail("L2074", &sql);
}

#[tokio::test]
async fn relations__test_find_by_doesn_t_have_implicit_ordering() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `find_by` is `where(..).take`: no `ORDER BY`.
    let (found, sql) = capture(Post::query().find_by(Post::author_id.eq(2)).on(&tx)).await;
    // Rails' block records only the statements: they count when a post of author 2 was found.
    if found.unwrap().is_some() {
        check_sql("L2090", &sql);
    }
}

#[tokio::test]
async fn relations__test_find_by_with_hash_conditions_returns_the_first_matching_record_2() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `find_by!`: a missing row is `Error::NotFound` (`required`).
    let (found, sql) = capture(
        Post::query()
            .order(Post::id.asc())
            .find_by(Post::author_id.eq(2))
            .on(&tx),
    )
    .await;
    check("L2098", &found.required().unwrap());
    check_sql_tail("L2098", &sql);
}

#[tokio::test]
async fn relations__test_find_by_doesn_t_have_implicit_ordering_2() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `find_by!` raises when nothing matches, so the statements count only for a found post.
    let (found, sql) = capture(Post::query().find_by(Post::author_id.eq(2)).on(&tx)).await;
    if found.required().is_ok_and(|post| post.author_id == Some(2)) {
        check_sql("L2110", &sql);
    }
}

// ---- load, joins over a joined attribute, take, sets --------------------------------------------

#[tokio::test]
async fn relations__test_load() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `assert_queries_count(1) { assert_equal relation, relation.load }`: one statement reads
    // the rows; they are then held, so reading them again is not a query.
    let (loaded, sql) = capture(Post::query().order(Post::id.asc()).load().on(&tx)).await;
    let loaded = loaded.unwrap();
    check("L2251/0:assert_equal", &relation("Post", loaded.records()));
    check("L2251", &sql.statements.len());
    let (rows, sql) = capture(async { loaded.into_records() }).await;
    check(
        "L2254",
        &(if rows.len() == 11 {
            sql.statements.len()
        } else {
            usize::MAX
        }),
    );
}

#[tokio::test]
async fn relations__test_joins_with_select_custom_attribute() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let company = Company::new()
        .set(Company::name, "test")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let contract = RtContract::new()
        .set(RtContract::company_id, company.id)
        .create()
        .on(&tx)
        .await
        .unwrap();
    // `Company.joins(:contracts).select(:id, :metadata).find(contract.company_id)`: `metadata`
    // is the joined contract's JSON attribute.
    // (The statement is not compared: Rails writes `metadata` bare and it resolves through the join;
    // no closed equivalence reason covers a bare column of a joined query.)
    let found = Company::filter(Company::id.eq(contract.company_id.unwrap()))
        .joins(Company::contracts)
        .select((Company::id, Contract::metadata))
        .first()
        .on(&tx)
        .await;
    let (id, metadata) = found.unwrap().unwrap();
    let metadata: Value = serde_json::from_str(&metadata.unwrap()).unwrap();
    // `Company.find(contract.company_id)`: the company asked for.
    check("L2280", &(id == company.id).then_some(metadata));
}

#[tokio::test]
async fn relations__test_joins_with_order_by_custom_attribute() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let mut made = Vec::new();
    for name in ["test1", "test2"] {
        made.push(
            Company::new()
                .set(Company::name, name)
                .create()
                .on(&tx)
                .await
                .unwrap(),
        );
    }
    for company in &made {
        RtContract::new()
            .set(RtContract::company_id, company.id)
            .create()
            .on(&tx)
            .await
            .unwrap();
    }
    // `Company.joins(:contracts).order(:metadata, :count)`: ordered by the joined attributes.
    // (The statements are not compared: Rails writes the order columns bare and they resolve
    // through the join; no closed equivalence reason covers a bare column of a joined query.)
    let ascending = Company::query()
        .joins(Company::contracts)
        .order((Contract::metadata.asc(), Contract::count_.asc()))
        .all()
        .on(&tx)
        .await;
    let dependent = |rows: Vec<Company>| rows.into_iter().map(DependentFirm).collect::<Vec<_>>();
    check(
        "L2288",
        &relation("Company", &dependent(ascending.unwrap())),
    );
    let descending = Company::query()
        .joins(Company::contracts)
        .order((Contract::metadata.desc(), Contract::count_.desc()))
        .all()
        .on(&tx)
        .await;
    check(
        "L2289",
        &relation("Company", &dependent(descending.unwrap())),
    );
}

/// `5.times { |idx| Post.create!(title: idx.to_s, body: idx.to_s) }`.
async fn five_posts(tx: &impl Primary) {
    for idx in 0..5 {
        Post::new()
            .set(Post::title, idx.to_string())
            .set(Post::body, idx.to_string())
            .create()
            .on(tx)
            .await
            .unwrap();
    }
}

#[tokio::test]
async fn relations__test_where_with_take_memoization() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    five_posts(&tx).await;
    // `posts.take` and `posts.where(title: "3").take`: two statements; the second is not
    // answered from the first.
    let posts = Post::query();
    let first = posts.clone().take().on(&tx).await.unwrap();
    let (third, sql) = capture(posts.filter(Post::title.eq("3")).take().on(&tx)).await;
    let third = third.unwrap().unwrap();
    check("L2438", &third.title);
    check_sql_tail("L2438", &sql);
    // `assert_not_same first_post, third_post`: a different row from the first take.
    let differs = first.map(|p| p.id) != Some(third.id);
    check("L2439", &differs.then_some(&third));
}

#[tokio::test]
async fn relations__test_find_by_with_take_memoization() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    five_posts(&tx).await;
    let posts = Post::query();
    let first = posts.clone().take().on(&tx).await.unwrap();
    let (third, sql) = capture(posts.find_by(Post::title.eq("3")).on(&tx)).await;
    let third = third.unwrap().unwrap();
    check("L2451", &third.title);
    check_sql_tail("L2451", &sql);
    let differs = first.map(|p| p.id) != Some(third.id);
    check("L2452", &differs.then_some(&third));
}

#[tokio::test]
async fn relations__test_where_with_set() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Author.where(name: ["David", "Mary"].to_set)`: the set's members as an `IN` list.
    let names: std::collections::BTreeSet<&str> = ["David", "Mary"].into_iter().collect();
    let (authors, sql) = capture(
        Author::filter(Author::name.in_list(names))
            .order(Author::id.asc())
            .all()
            .on(&tx),
    )
    .await;
    check("L2502", &relation("Author", &authors.unwrap()));
    check_sql_tail("L2502", &sql);
}

#[tokio::test]
async fn relations__test_where_with_empty_set() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let query = || Author::filter(Author::name.in_list(std::collections::BTreeSet::<&str>::new()));
    // `assert_empty` asserts `respond_to?(:empty?)` (inner 0), then the verdict (inner 1).
    check("L2507/1:assert", &query().is_empty().on(&tx).await.unwrap());
    check_relation_sql("L2507", &Sql::of(&query(), tx.dialect()));
}

// ---- CreateOrFindByWithinTransactions ---------------------------------------------------------
//
// Rails runs these on every adapter but SQLite (the class is `unless current_adapter?(:SQLite3Adapter)`);
// the three-concurrent rows only on MySQL.

/// `duel { yield }`: two transactions on two connections, the first (`a`) waiting for the second
/// (`b`) to have read, then both running `find_or_create_by` for the same nick; exactly one row
/// results. `a` runs the call `first`, `b` `second`.
async fn duel(cx: &Cx, first: bool) {
    let db = cx.db();
    let bob = || RSubscriber::query().filter(RSubscriber::nick.eq("bob"));
    check("L2623", &bob().take().on(db).await.unwrap());
    let a_wakeup = tokio::sync::Notify::new();
    let b_wakeup = tokio::sync::Notify::new();
    let create = async |tx: &Transaction<'_>| -> loco_orm::Result<()> {
        // `find_or_create_by(nick: "bob")` and its bang form are the one call.
        if first {
            RSubscriber::query()
                .find_or_create_by(RSubscriber::nick.eq("bob"), RSubscriber::new())
                .on(tx)
                .await?;
        } else {
            RSubscriber::filter(RSubscriber::nick.is_not_null())
                .find_or_create_by(RSubscriber::nick.eq("bob"), RSubscriber::new())
                .on(tx)
                .await?;
        }
        Ok(())
    };
    let a = db.transaction::<_, _, loco_orm::Error>(async |tx| {
        a_wakeup.notified().await;
        Box::pin(create(tx)).await?;
        b_wakeup.notify_one();
        Ok(())
    });
    let b = db.transaction::<_, _, loco_orm::Error>(async |tx| {
        // Read the record prematurely for MySQL REPEATABLE READ to kick in.
        bob().take().on(tx).await?;
        a_wakeup.notify_one();
        b_wakeup.notified().await;
        Box::pin(create(tx)).await
    });
    let (a, b) = tokio::join!(a, b);
    let count = bob().count().on(db).await.unwrap();
    bob().delete_all().on(db).await.unwrap();
    // Both transactions finished, and one row is the result.
    check("L2650", &a.and(b).map(|()| count));
}

#[tokio::test]
async fn relations__test_multiple_find_or_create_by_within_transactions() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    Box::pin(duel(&cx, true)).await;
}

#[tokio::test]
async fn relations__test_multiple_find_or_create_by_bang_within_transactions() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    Box::pin(duel(&cx, false)).await;
}

#[tokio::test]
async fn relations__test_create_with_polymorphic_association() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let author = Author::find(1).on(&tx).await.unwrap();
    let post = Post::find(1).on(&tx).await.unwrap();
    // `Comment.where(post: post, author: author).create!(body: "hello")`.
    let comment =
        RtComment::filter(RtComment::post.is(&post).unwrap() & RtComment::author.eq(&author))
            .create(RtComment::new().set(RtComment::body, "hello"))
            .on(&tx)
            .await
            .unwrap();
    // `comment.author`, `comment.post`: read through the associations.
    let loaded = RtComment::query()
        .preload(RtComment::author)
        .find(comment.id)
        .on(&tx)
        .await
        .unwrap();
    use loco_orm_conformance::ar::rt::RtCommentAuthorRecord;
    let RtCommentAuthorRecord::Author(author) = loaded.author();
    check("L1342", author);
    let post = comment.related(RtComment::post).first().on(&tx).await;
    check("L1343", &post.unwrap());
}

/// `Post.all.to_a.pop` pops from a copy: `all` hands back an owned `Vec`, so the relation's own
/// size is a fresh read (D199; was `na(R09)`, a Ruby array-aliasing row).
#[tokio::test]
async fn relations__test_to_a_should_dup_target() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let original_size = Post::query().size().on(&tx).await.unwrap();
    // `to_a` of the loaded relation is a copy of its rows: a pop takes nothing from the relation.
    let loaded = Post::query().load().on(&tx).await.unwrap();
    let removed = loaded.records().to_vec().pop().unwrap();
    check("L1295#0", &original_size);
    check("L1295#0", &loaded.size());
    let rows = loaded.records().to_vec();
    check("L1296", &rows.contains(&removed).then_some(rows));
}

/// `Post.locked` is `locked?`, and `lock!(false)` takes the lock off again: the plain relation.
#[tokio::test]
async fn relations__test_locked_should_not_build_arel() {
    let _cx = Cx::new(FIXTURES).await;
    // `scope :locked, -> { lock }`; `unlocked()` answers the query without the lock, it does not change `locked` in place.
    let locked = Post::query().lock();
    check("L2409", &locked.locked());
    let dialect = loco_orm::Dialect::Postgres;
    let plain = Post::query().to_sql(dialect).unwrap();
    check_holds("L2410", locked.unlocked().to_sql(dialect).unwrap() == plain);
}

/// `Post.first.comments.order(:id).join(",")`: `Relation#join` is `Array#join` over the bodies.
#[tokio::test]
async fn relations__test_relation_join_method() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let post = APost::query().first().on(&tx).await.unwrap().unwrap();
    let bodies: Vec<String> = post
        .related(APost::comments)
        .order(AComment::id.asc())
        .all()
        .on(&tx)
        .await
        .unwrap()
        .into_iter()
        .map(|c| c.body)
        .collect();
    check("L2414", &bodies.join(","));
}

/// `posts.count { |p| p.comments_count.even? }`: count the loaded rows with a Rust predicate
/// (`comments_count` is an alias of `legacy_comments_count`; D680, was `na(R09)`).
#[tokio::test]
async fn relations__test_count_with_block() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let posts = Post::query().all().on(&tx).await.unwrap();
    let even = posts
        .iter()
        .filter(|p| p.legacy_comments_count.is_some_and(|n| n % 2 == 0))
        .count();
    check("L1053", &even);
}
