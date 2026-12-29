//! `finder_test.rb`.

use loco_orm::raw::condition;
use loco_orm::types::cast;
use loco_orm_conformance::ar::assoc;
use loco_orm_conformance::ar::assoc::q3::AliasedTopic;
use loco_orm_conformance::ar::assoc::t3::Topic as ST;
use loco_orm_conformance::ar::hm::HmTopic;
use loco_orm_conformance::ar::js::RepliesTopics;
use loco_orm_conformance::models::Topic;
use loco_orm_conformance::oracle::unchecked;
use loco_orm_conformance::prelude::*;

/// `fixtures :topics, ...` (`finder_test.rb:34`); the tests ported here read topics only.
const FIXTURES: &[&str] = &["topics"];

/// `Topic.where("title = '<title>'")`.
fn titled(title: &str) -> Query<ST> {
    ST::filter(condition(&format!("title = '{title}'")))
}

/// `9999999999999999999999999999999`: no `bigint` holds it.
const LARGE_NUMBER: &str = "9999999999999999999999999999999";

/// The keys that these numbers name. A number no key can hold names no row, and Rails leaves it out of the
/// list as well (`id: [1, <large>]` is `id = 1`, and the large one alone is `1=0`).
fn topic_ids(numbers: &[&str]) -> Vec<Id<ST>> {
    numbers
        .iter()
        .filter_map(|number| cast::integer_for_write(number, 8).ok().flatten())
        .map(Id::new)
        .collect()
}

/// `assert_raises(.., match: pattern) { .. }`: the error's class, and where `message =~ pattern` found it.
fn check_raised_match<T: std::fmt::Debug>(key: &str, found: &loco_orm::Result<T>, pattern: &str) {
    check_err(key, found);
    let message = found.as_ref().err().map(ToString::to_string);
    check(
        &format!("{key}/2:assert"),
        &message.and_then(|text| text.find(pattern)),
    );
}

#[tokio::test]
async fn finder__test_take() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    check("L791", &titled("The First Topic").take().on(&tx).await);
}

#[tokio::test]
async fn finder__test_take_failing() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let found = titled("This title does not exist").take().on(&tx).await;
    check("L795", &found);
}

#[tokio::test]
async fn finder__test_take_bang_present() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let found = titled("The Second Topic of the day")
        .take_or_fail()
        .on(&tx)
        .await;
    check("L799", &found.is_ok());
    check("L799/0:assert_equal", &found);
}

#[tokio::test]
async fn finder__test_take_bang_missing() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let found = titled("This title does not exist")
        .take_or_fail()
        .on(&tx)
        .await;
    check_raised_match("L805", &found, "Couldn't find Topic");
}

#[tokio::test]
async fn finder__test_sole() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    check("L811", &titled("The First Topic").sole().on(&tx).await);
    let by = ST::query()
        .find_sole_by(condition("title = 'The First Topic'"))
        .on(&tx)
        .await;
    check("L812", &by);
}

#[tokio::test]
async fn finder__test_sole_failing_none() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let none = titled("This title does not exist").sole().on(&tx).await;
    check_raised_match("L816", &none, "Couldn't find Topic");
    let by = ST::query()
        .find_sole_by(condition("title = 'This title does not exist'"))
        .on(&tx)
        .await;
    check_raised_match("L819", &by, "Couldn't find Topic");
}

#[tokio::test]
async fn finder__test_sole_failing_many() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let carl = || condition("author_name = 'Carl'");
    let many = ST::filter(carl()).sole().on(&tx).await;
    check_raised_match("L825", &many, "Wanted only one Topic");
    let by = ST::query().find_sole_by(carl()).on(&tx).await;
    check_raised_match("L828", &by, "Wanted only one Topic");
}

#[tokio::test]
async fn finder__test_first() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let first = titled("The Second Topic of the day").first().on(&tx).await;
    check("L853", &first.map(|t| t.map(|t| t.title)));
}

#[tokio::test]
async fn finder__test_first_failing() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let first = titled("The Second Topic of the day!").first().on(&tx).await;
    check("L857", &first);
}

#[tokio::test]
async fn finder__test_first_bang_present() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let found = titled("The Second Topic of the day")
        .first_or_fail()
        .on(&tx)
        .await;
    check("L861", &found.is_ok());
    check("L861/0:assert_equal", &found);
}

#[tokio::test]
async fn finder__test_first_bang_missing() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let found = titled("This title does not exist")
        .first_or_fail()
        .on(&tx)
        .await;
    check_raised_match("L867", &found, "Couldn't find Topic");
}

#[tokio::test]
async fn finder__test_second() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let second = Topic::query().second().on(&tx).await;
    check("L889", &second.map(|t| t.map(|t| t.title)));
}

#[tokio::test]
async fn finder__test_second_with_offset() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let second = ST::query().offset(3).second().on(&tx).await;
    check("L893", &second);
}

#[tokio::test]
async fn finder__test_third() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let third = Topic::query().third().on(&tx).await;
    check("L913", &third.map(|t| t.map(|t| t.title)));
}

#[tokio::test]
async fn finder__test_fourth() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let fourth = Topic::query().fourth().on(&tx).await;
    check("L937", &fourth.map(|t| t.map(|t| t.title)));
}

#[tokio::test]
async fn finder__test_fifth() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let fifth = Topic::query().fifth().on(&tx).await;
    check("L961", &fifth.map(|t| t.map(|t| t.title)));
}

#[tokio::test]
async fn finder__test_second_to_last() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let title = ST::query().second_to_last().on(&tx).await;
    check("L985", &title.map(|t| t.map(|t| t.title)));
    for (line, offset) in [("L988", 1), ("L989", 2), ("L990", 3)] {
        let row = ST::query().offset(offset).second_to_last().on(&tx).await;
        check(line, &row);
    }
    for (line, offset) in [("L991", 4), ("L992", 5)] {
        let row = ST::query().offset(offset).second_to_last().on(&tx).await;
        check(line, &row);
    }
    check("L995", &ST::query().limit(1).second().on(&tx).await);
    check("L996", &ST::query().limit(1).second_to_last().on(&tx).await);
}

#[tokio::test]
async fn finder__test_third_to_last() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let title = ST::query().third_to_last().on(&tx).await;
    check("L1014", &title.map(|t| t.map(|t| t.title)));
    for (line, offset) in [
        ("L1017", 1),
        ("L1018", 2),
        ("L1019", 3),
        ("L1020", 4),
        ("L1021", 5),
    ] {
        let row = ST::query().offset(offset).third_to_last().on(&tx).await;
        check(line, &row);
    }
    check("L1024", &ST::query().limit(1).third().on(&tx).await);
    check("L1025", &ST::query().limit(1).third_to_last().on(&tx).await);
    check("L1026", &ST::query().limit(2).third().on(&tx).await);
    check("L1027", &ST::query().limit(2).third_to_last().on(&tx).await);
}

#[tokio::test]
async fn finder__test_last_bang_present() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let found = titled("The Second Topic of the day")
        .last_or_fail()
        .on(&tx)
        .await;
    check("L1055", &found.is_ok());
    check("L1055/0:assert_equal", &found);
}

#[tokio::test]
async fn finder__test_last_bang_missing() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let found = titled("This title does not exist")
        .last_or_fail()
        .on(&tx)
        .await;
    check_raised_match("L1061", &found, "Couldn't find Topic");
}

#[tokio::test]
async fn finder__test_last_with_integer_and_order_should_keep_the_order() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let last_two = ST::query().order(ST::title.asc()).last_n(2).on(&tx).await;
    check("L1081", &last_two);
}

#[tokio::test]
async fn finder__test_find_with_string() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Topic.find("1")`, as `Category.find(params[:id])`: the text is read as a key.
    let id: Id<ST> = "1".parse().unwrap();
    let found = ST::find(id).on(&tx).await.unwrap();
    check("L188", &found.title);
}

#[tokio::test]
async fn finder__test_find_on_relation_with_large_number() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `find(<large>)`: `find` takes one key, so the largest one stands for the number.
    let missing = ST::filter(condition("1=1"))
        .find(Id::new(i64::MAX))
        .on(&tx)
        .await;
    check_err("L713", &missing);
    let found = ST::filter(ST::id.in_list(topic_ids(&["1", LARGE_NUMBER])))
        .find(Id::new(1))
        .on(&tx)
        .await;
    check("L716", &found);
}

#[tokio::test]
async fn finder__test_find_by_on_relation_with_large_number() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let missing = ST::filter(condition("1=1"))
        .find_by(ST::id.in_list(topic_ids(&[LARGE_NUMBER])))
        .on(&tx)
        .await;
    check("L720", &missing);
    let found = ST::filter(ST::id.in_list(topic_ids(&["1", LARGE_NUMBER])))
        .find_by(ST::id.eq(Id::new(1)))
        .on(&tx)
        .await;
    check("L721", &found);
}

#[tokio::test]
async fn finder__test_find_by_bang_on_relation_with_large_number() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let missing = ST::filter(condition("1=1"))
        .find_by(ST::id.in_list(topic_ids(&[LARGE_NUMBER])))
        .on(&tx)
        .await
        .required();
    check_err("L725", &missing);
    let found = ST::filter(ST::id.in_list(topic_ids(&["1", LARGE_NUMBER])))
        .find_by(ST::id.eq(Id::new(1)))
        .on(&tx)
        .await
        .required();
    check("L728", &found);
}

#[tokio::test]
async fn finder__test_find_on_hash_conditions_with_numeric_range_for_string() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    ST::new()
        .set(ST::title, "12 Factor App")
        .set(ST::author_email_address, "test@test.com")
        .set(ST::written_on, tx.now().naive_utc())
        .create()
        .on(&tx)
        .await
        .unwrap();
    // `where(title: 10..2)`: the ends are compared as text, `BETWEEN '10' AND '2'`.
    let found = ST::filter(ST::title.between("10", "2"))
        .all()
        .on(&tx)
        .await;
    check("L1459", &found);
}

#[tokio::test]
async fn finder__test_finder_with_offset_string() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Topic.offset("3")`: the text is read as a number.
    let offset: u64 = "3".parse().unwrap();
    check("L1942", &ST::query().offset(offset).all().on(&tx).await);
}

#[tokio::test]
async fn finder__test_exists_returns_false_with_false_arg() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Topic.exists?(false)`: false asks for no row, which is `none()`.
    check("L289", &ST::query().none().exists().on(&tx).await);
}

/// `Topic.exists?(...)` with typed conditions (D1961). L201, L202 and L204 pass an argument no
/// typed key can hold: an integer outside `bigint`, `nil`, an array of numbers.
#[tokio::test]
async fn finder__test_exists() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    check(
        "L192",
        &ST::filter(ST::id.eq(Id::new(1))).exists().on(&tx).await,
    );
    check(
        "L193",
        &ST::filter(ST::id.eq(Id::new("1".parse().unwrap())))
            .exists()
            .on(&tx)
            .await,
    );
    check("L194", &titled("The First Topic").exists().on(&tx).await);
    check(
        "L195",
        &AliasedTopic::filter(AliasedTopic::heading.eq("The First Topic"))
            .exists()
            .on(&tx)
            .await,
    );
    check(
        "L196",
        &ST::filter(ST::author_name.eq("Mary"))
            .filter(ST::approved.eq(true))
            .exists()
            .on(&tx)
            .await,
    );
    check(
        "L198",
        &ST::filter(ST::id.in_list([Id::new(1), Id::new(9999)]))
            .exists()
            .on(&tx)
            .await,
    );
    check(
        "L200",
        &ST::filter(ST::id.eq(Id::new(45))).exists().on(&tx).await,
    );
    check(
        "L197",
        &ST::filter(condition("parent_id = ?").bind(1_i64))
            .exists()
            .on(&tx)
            .await,
    );
    let typed_key = "a key is an `Id<Topic>`: there is no value of the type to ask with";
    unchecked("L201", &["assert_equal"], typed_key);
    unchecked("L202", &["assert_equal"], typed_key);
    unchecked("L204", &["assert_raises"], typed_key);
}

// ---- Q5: `exists?` over a joined, distinct, offset relation ---------------------------

/// `fixtures :posts, :comments, ...` (`finder_test.rb:36`), for the rows over `Post`.
const POST_FIXTURES: &[&str] = &["posts", "comments", "authors", "author_addresses"];

/// `Post.left_joins(:comments).distinct`.
fn posts_with_comments() -> Query<assoc::Post, (assoc::Post, loco_orm::scope::Opt<assoc::Comment>)>
{
    assoc::Post::query()
        .left_joins(assoc::Post::comments)
        .distinct()
}

#[tokio::test]
async fn finder__test_exists_with_distinct_and_offset_and_joins() {
    let cx = Cx::new(POST_FIXTURES).await;
    let tx = cx.tx().await;
    let (found, sql) = capture(posts_with_comments().offset(10).exists().on(&tx)).await;
    check("L347", &found);
    check_sql("L347", &sql);
    let (found, sql) = capture(posts_with_comments().offset(11).exists().on(&tx)).await;
    check("L348", &found);
    check_sql("L348", &sql);
}

#[tokio::test]
async fn finder__test_find_on_association_proxy_conditions() {
    let cx = Cx::new(POST_FIXTURES).await;
    let tx = cx.tx().await;
    // `Comment.where(post_id: authors(:david).posts)`: the association is a subquery.
    let (rows, sql) = Box::pin(capture(async {
        let david = assoc::Author::query().find(1).on(&tx).await?;
        assoc::Comment::filter(
            assoc::Comment::post_id
                .in_query(david.related(assoc::Author::posts).select(assoc::Post::id)),
        )
        .all()
        .on(&tx)
        .await
    }))
    .await;
    let ids = rows.map(|rows| {
        let mut ids: Vec<_> = rows.iter().map(|c| c.id).collect();
        ids.sort();
        ids
    });
    check("L1426", &ids);
    check_sql("L1426", &sql);
}

#[tokio::test]
async fn finder__test_skip_query_cache_for_exists() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let cache = Cached::new(&tx);
    let (_, sql) = Box::pin(capture(async {
        let _ = Topic::query().exists().on(&cache).await;
        Topic::query().exists().on(&cache).await
    }))
    .await;
    check("L2020", &sql.statements.len());
    let (_, sql) = Box::pin(capture(async {
        let _ = Topic::query().skip_query_cache().exists().on(&cache).await;
        Topic::query().skip_query_cache().exists().on(&cache).await
    }))
    .await;
    check("L2025", &sql.statements.len());
}

#[tokio::test]
async fn finder__test_skip_query_cache_for_exists_with_a_limited_eager_load() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let cache = Cached::new(&tx);
    // `Topic.eager_load(:replies).limit(1)`: the table joined with itself, under the alias Rails gives it.
    let eager = || {
        HmTopic::query()
            .eager_load_as::<RepliesTopics, _, _>(HmTopic::replies)
            .limit(1)
    };
    let (_, sql) = Box::pin(capture(async {
        let _ = eager().exists().on(&cache).await;
        eager().exists().on(&cache).await
    }))
    .await;
    check("L2034", &sql.statements.len());
    let (_, sql) = Box::pin(capture(async {
        let _ = eager().skip_query_cache().exists().on(&cache).await;
        eager().skip_query_cache().exists().on(&cache).await
    }))
    .await;
    check("L2039", &sql.statements.len());
}

// ---- STI row (unit T3, D126) -------------------------------------------------------------------
mod sti {
    use loco_orm::raw::{self, condition};
    use loco_orm_conformance::ar::Account;
    use loco_orm_conformance::prelude::*;
    use serde_json::{json, Value};

    /// `Account.find_by_sql("SELECT * FROM accounts INNER JOIN companies ..")`: every row is an
    /// `Account`, even though the joined `companies` row has a `type`.
    #[tokio::test]
    async fn finder__test_find_by_sql_with_sti_on_joined_table() {
        let cx = Cx::new(&["accounts", "companies"]).await;
        let tx = cx.tx().await;
        let accounts = raw::query::<Account>(
            "SELECT * FROM accounts INNER JOIN companies ON companies.id = accounts.firm_id",
        )
        .all()
        .on(&tx)
        .await
        .unwrap();
        let mut classes: Vec<Value> = accounts
            .iter()
            .map(|_| json!({ "__class": "Account" }))
            .collect();
        classes.dedup();
        check("L771", &classes);
    }

    /// `Topic.find(1).parent` raises on a nil key, and `Topic.find(2).topic` reads the parent.
    /// A nil key matches no row here, so the read that must find one is `NotFound`; the second half
    /// is the `Reply#topic` read (D126).
    #[tokio::test]
    async fn finder__test_unexisting_record_exception_handling() {
        use loco_orm_conformance::ar::assoc::t3::{Reply, Topic};
        let cx = Cx::new(&["topics"]).await;
        let tx = cx.tx().await;
        let first = Topic::find(Id::new(1)).on(&tx).await.unwrap();
        let with_id = match first.parent_id {
            Some(id) => condition("id = ?").bind(id.into_inner()),
            None => condition("id = CAST(? AS bigint)").bind_null(),
        };
        let parent = Topic::filter(with_id).first().on(&tx).await.required();
        check_err("L1355", &parent);
        let second = Reply::find(Id::new(2)).on(&tx).await.unwrap();
        let topic = second.related(Reply::topic).first().on(&tx).await;
        topic.unwrap();
    }
}
