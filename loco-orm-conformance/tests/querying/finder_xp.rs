//! `finder_test.rb` rows left at na(R03) whose condition string is a raw `where` / `having` with
//! values (unit XP, D3503): `where(["name = ?", v])` is `filter(raw::condition("name = ?").bind(v))`,
//! `find_by("id = ?", id)` is `find_by` of that condition, `find_by!` is `take_or_fail`.

use loco_orm::raw::condition;
use loco_orm::sql::sum;
use loco_orm_conformance::fixtures;
use loco_orm_conformance::models::{Company, Developer, Post, Topic};
use loco_orm_conformance::oracle::check_held;
use loco_orm_conformance::prelude::*;
use serde_json::json;

const FIXTURES: &[&str] = &["companies", "topics", "developers", "posts", "authors"];

/// `assert_kind_of Firm, company`: the STI class the `type` column names.
#[allow(
    clippy::ref_option,
    reason = "the helper is called with `&row.column` at every call site; `Option<&T>` would need `.as_ref()` at each"
)]
fn class_of(company: &Option<Company>) -> serde_json::Value {
    json!({ "__class": company.as_ref().and_then(|c| c.type_.clone()).unwrap_or_default() })
}

#[tokio::test]
async fn finder__test_find_with_group_and_sanitized_having_method() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Developer.group(:salary).having("sum(salary) > ?", 10000).select("salary")`
    let salaries: Vec<Option<i32>> = Developer::query()
        .group(Developer::salary)
        .having(condition("sum(salary) > ?").bind(10_000_i64))
        .select(Developer::salary)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L748", &i64::try_from(salaries.len()).unwrap());
    let mut distinct = salaries.clone();
    distinct.sort_unstable();
    distinct.dedup();
    check("L749", &i64::try_from(distinct.len()).unwrap());
    check_held(
        "L750",
        &["assert"],
        salaries.iter().all(|s| s.unwrap_or(0) > 10_000),
    );
}

#[tokio::test]
async fn finder__test_bind_variables() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let by_name = |name: &str| {
        Company::filter(condition("name = ?").bind(name.to_owned()))
            .first()
            .on(&tx)
    };
    check("L1629", &class_of(&by_name("37signals").await.unwrap()));
    check("L1630", &by_name("37signals!").await.unwrap());
    check("L1631", &by_name("37signals!' OR 1=1").await.unwrap());
    let topic = Topic::filter(condition("id = ?").bind(1_i64))
        .first()
        .on(&tx)
        .await
        .unwrap();
    check_held(
        "L1632",
        &["assert_kind_of"],
        topic.and_then(|t| t.written_on).is_some(),
    );
    check_err(
        "L1633",
        &Company::filter(condition("id=? AND name = ?").bind(2_i64))
            .first()
            .on(&tx)
            .await,
    );
    check_err(
        "L1636",
        &Company::filter(condition("id=?").bind(2_i64).bind(3_i64).bind(4_i64))
            .first()
            .on(&tx)
            .await,
    );
}

#[tokio::test]
async fn finder__test_bind_variables_with_quotes() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let name = "37signals' go'es against";
    Company::new()
        .set(Company::name, name)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let found = Company::filter(condition("name = ?").bind(name.to_owned()))
        .first()
        .on(&tx)
        .await
        .unwrap();
    check_held(
        "L1643",
        &["assert"],
        found.is_some_and(|c| c.name.as_deref() == Some(name)),
    );
}

#[tokio::test]
async fn finder__test_named_bind_variables_with_quotes() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let name = "37signals' go'es against";
    Company::new()
        .set(Company::name, name)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let found = Company::filter(condition("name = :name").bind_named("name", name.to_owned()))
        .first()
        .on(&tx)
        .await
        .unwrap();
    check_held(
        "L1648",
        &["assert"],
        found.is_some_and(|c| c.name.as_deref() == Some(name)),
    );
}

#[tokio::test]
async fn finder__test_named_bind_variables() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let by_name = |name: &str| {
        Company::filter(condition("name = :name").bind_named("name", name.to_owned()))
            .first()
            .on(&tx)
    };
    check("L1652", &class_of(&by_name("37signals").await.unwrap()));
    check("L1653", &by_name("37signals!").await.unwrap());
    check("L1654", &by_name("37signals!' OR 1=1").await.unwrap());
    let topic = Topic::filter(condition("id = :id").bind_named("id", 1_i64))
        .first()
        .on(&tx)
        .await
        .unwrap();
    check_held(
        "L1655",
        &["assert_kind_of"],
        topic.and_then(|t| t.written_on).is_some(),
    );
}

const fn eager_other() -> i64 {
    fixtures::posts::EAGER_OTHER
}

#[tokio::test]
async fn finder__test_find_by_with_non_hash_conditions_returns_the_first_matching_record() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Post.find_by("id = #{id}")`: the value is part of the text.
    let found = Post::query()
        .find_by(condition(&format!("id = {}", eager_other())))
        .on(&tx)
        .await
        .unwrap();
    check("L1950", &found);
}

#[tokio::test]
async fn finder__test_find_by_with_multi_arg_conditions_returns_the_first_matching_record() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let found = Post::query()
        .find_by(condition("id = ?").bind(eager_other()))
        .on(&tx)
        .await
        .unwrap();
    check("L1954", &found);
}

#[tokio::test]
async fn finder__test_find_by_with_non_hash_conditions_returns_the_first_matching_record_2() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `find_by!` is `take_or_fail`: the record, or `RecordNotFound`.
    let found = Post::filter(condition(&format!("id = {}", eager_other())))
        .take_or_fail()
        .on(&tx)
        .await;
    check("L1979", &found);
}

#[tokio::test]
async fn finder__test_find_by_with_multi_arg_conditions_returns_the_first_matching_record_2() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let found = Post::filter(condition("id = ?").bind(eager_other()))
        .take_or_fail()
        .on(&tx)
        .await;
    check("L1983", &found);
}

#[tokio::test]
async fn finder__test_find_by_raises_recordnotfound_if_the_record_is_missing() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let missing = Post::filter(condition("1 = 0"))
        .take_or_fail()
        .on(&tx)
        .await;
    check_err("L1991", &missing);
    check("L1995", &missing.err().map(|e| e.to_string()));
}

#[loco_orm::projection(loco_orm_conformance::ar::assoc::r3::RAuthor)]
struct AuthorPostTotal {
    id: Id<loco_orm_conformance::ar::assoc::r3::RAuthor>,
    #[select(loco_orm::sql::raw_expr::<i64>("COUNT(*)"))]
    total_posts: Option<i64>,
}

#[tokio::test]
async fn finder__test_include_on_unloaded_relation_with_having_referencing_aliased_select() {
    use loco_orm_conformance::ar::assoc::r3::RAuthor;
    let cx = Cx::new(&["authors", "posts"]).await;
    if loco_orm_conformance::oracle::rails_skipped() {
        return;
    }
    let tx = cx.tx().await;
    // `Author.select("COUNT(*) as total_posts", "authors.*").joins(:posts).group(:id)
    // .having("total_posts > 2").include?(author)`: the select alias is the projection's field, and `include?` asks
    // whether the relation has a row with the author's key.
    for (line, label) in [
        ("L524", fixtures::authors::BOB),
        ("L525", fixtures::authors::MARY),
    ] {
        let author = RAuthor::find(Id::new(label)).on(&tx).await.unwrap();
        let included = RAuthor::filter(RAuthor::id.eq(author.id))
            .joins(RAuthor::posts)
            .group(RAuthor::id)
            .having(condition("total_posts > 2"))
            .select_as::<AuthorPostTotal>()
            .exists()
            .on(&tx)
            .await;
        check(line, &included.unwrap());
    }
}
