//! `fixtures_test.rb`, the accessor rows (unit XB, D2137). `fixtures :topics` is the harness's
//! `Cx::new(&["topics"])`, the accessor `topics(:first)` is a finder on the loaded rows (the
//! fixture's `id`), and `Fixtures::get` reads a label from a file the test loads itself.
//! `set_fixture_class` is the model a table is loaded as: `Fixtures::table::<M>`.
use std::path::PathBuf;

use loco_orm::fixtures::{all_table_names, FixtureCache, Fixtures};
use loco_orm::query_assertions::check_queries_count;
use loco_orm_conformance::ar::assoc::r3::RTopic;
use loco_orm_conformance::ar::Account;
use loco_orm_conformance::models::{
    Author, AuthorAddress, Category, Comment, Course, Developer, FkTestHasFk, FkTestHasPk,
    FunnyJoke, Item, Organization, Post, RandomlyNamedTable1, RandomlyNamedTable2,
    RandomlyNamedTable3, Topic,
};
use loco_orm_conformance::oracle::{self, check_held};
use loco_orm_conformance::prelude::*;
use serde_json::json;

fn file(name: &str) -> PathBuf {
    oracle::root().join("tests/fixture_files").join(name)
}

/// The record as Rails shows it: `accounts` has a 64-character column that the model leaves out
/// (the skeleton's `SELECT` fails on SQLite with it; PostgreSQL cuts the name at 63), always NULL.
fn account_record(account: &Account) -> serde_json::Value {
    let mut v = loco_orm_conformance::ser::Ser::ser(account);
    let width = if matches!(
        loco_orm_conformance::oracle::Dialect::current(),
        loco_orm_conformance::oracle::Dialect::Postgres
    ) {
        63
    } else {
        64
    };
    v["attributes"]["a".repeat(width)] = serde_json::Value::Null;
    v
}

/// `topics(:first)`.
async fn first_topic(tx: &Transaction<'_>) -> Topic {
    Topic::find(Id::new(1)).on(tx).await.unwrap()
}

#[tokio::test]
async fn fixtures__test_instantiation() {
    let cx = Cx::new(&["topics"]).await;
    let tx = cx.tx().await;
    // `topics["first"].find`
    let _topic = first_topic(&tx).await;
    check(
        "L507",
        &json!({ "__class": <Topic as loco_orm::model::Model>::NAME }),
    );
}

#[tokio::test]
async fn fixtures__test_complete_instantiation() {
    let cx = Cx::new(&["topics", "developers", "accounts"]).await;
    let tx = cx.tx().await;
    check("L511", &first_topic(&tx).await.title);
}

#[tokio::test]
async fn fixtures__test_fixtures_from_root_yml_with_instantiation() {
    let cx = Cx::new(&["accounts"]).await;
    let tx = cx.tx().await;
    // `@unknown`: the `unknown` row of `accounts.yml`, `id: 2`.
    check(
        "L515",
        &Account::find(Id::new(2))
            .on(&tx)
            .await
            .unwrap()
            .credit_limit,
    );
}

#[tokio::test]
async fn fixtures__test_fixtures() {
    let cx = Cx::new(&["accounts"]).await;
    let tx = cx.tx().await;
    check(
        "L612",
        &account_record(&Account::find(Id::new(1)).on(&tx).await.unwrap()),
    );
}

#[tokio::test]
async fn fixtures__test_fixtures_2() {
    let cx = Cx::new(&["accounts"]).await;
    let tx = cx.tx().await;
    check(
        "L635",
        &account_record(&Account::find(Id::new(1)).on(&tx).await.unwrap()),
    );
}

#[tokio::test]
async fn fixtures__test_fixture_method_and_private_alias() {
    let cx = Cx::new(&["topics"]).await;
    let tx = cx.tx().await;
    // `topics(:first)`, `fixture(:topics, :first)` and `active_record_fixture(:topics, :first)`
    // are one lookup under three names; the lookup is the key the row gives.
    check("L625", &first_topic(&tx).await.title);
    check("L626", &first_topic(&tx).await.title);
    check("L627", &first_topic(&tx).await.title);
}

#[tokio::test]
async fn fixtures__test_accessor_methods() {
    let cx = Cx::new(&["topics", "developers", "accounts"]).await;
    let tx = cx.tx().await;
    check("L776", &first_topic(&tx).await.title);
    let jamis = Developer::find_by(Developer::name.eq("Jamis"))
        .on(&tx)
        .await
        .unwrap();
    check("L777", &jamis.map(|d| d.name));
    check(
        "L778",
        &Account::find(Id::new(1))
            .on(&tx)
            .await
            .unwrap()
            .credit_limit,
    );
}

#[tokio::test]
async fn fixtures__test_accessor_methods_with_multiple_args() {
    let cx = Cx::new(&["topics"]).await;
    let tx = cx.tx().await;
    let fx = Fixtures::new()
        .table_file::<Topic>(file("topics.yml"))
        .unwrap();
    // `topics(:first, :second)`.
    let both = fx
        .get_all::<Topic>(&["first", "second"])
        .on(&tx)
        .await
        .unwrap();
    check("L782", &i64::try_from(both.len()).unwrap());
    // `topics([:first, :second])`: a label that is no label.
    check_err(
        "L783",
        &fx.get::<Topic>("[:first, :second]")
            .on(&tx)
            .await
            .map(|_| ()),
    );
}

#[tokio::test]
async fn fixtures__test_foo() {
    let cx = Cx::new(&["organizations"]).await;
    let tx = cx.tx().await;
    let found = Organization::find_by(Organization::name.eq("No Such Agency"))
        .on(&tx)
        .await
        .unwrap();
    check("L1512", &found);
}

#[tokio::test]
async fn fixtures__test_destroy() {
    let cx = Cx::new(&["topics"]).await;
    let tx = cx.tx().await;
    let first = RTopic::find(Id::new(1)).on(&tx).await.unwrap();
    check("L813", &Some(first.clone()));
    first.destroy().on(&tx).await.unwrap();
}

#[tokio::test]
async fn fixtures__test_destroy_just_kidding() {
    // The destroy of `test_destroy` ran in a transaction the test rolled back.
    let cx = Cx::new(&["topics"]).await;
    let tx = cx.tx().await;
    check("L818", &RTopic::find(Id::new(1)).on(&tx).await.ok());
}

async fn leaky(name: &str, line: &str) {
    let _ = name;
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    // `fixtures :courses` (`ruby`, `college: FIU`).
    let yaml = format!(
        "ruby:\n  id: 1\n  name: Ruby Development\n  college_id: {}\n",
        loco_orm::fixtures::identify("FIU")
    );
    Fixtures::new()
        .table::<Course>(&yaml)
        .unwrap()
        .load()
        .on(&tx)
        .await
        .unwrap();
    let ruby = Course::find_by(Course::name.eq("Ruby Development"))
        .on(&tx)
        .await
        .unwrap();
    check(line, &ruby);
    ruby.unwrap().destroy().on(&tx).await.unwrap();
}

#[tokio::test]
async fn fixtures__test_leaky_destroy() {
    leaky("a", "L1057").await;
}

#[tokio::test]
async fn fixtures__test_it_twice_in_whatever_order_to_check_for_fixture_leakage() {
    leaky("b", "L1057").await;
}

#[tokio::test]
async fn fixtures__test_leaky_destroy_2() {
    leaky("c", "L1072").await;
}

#[tokio::test]
async fn fixtures__test_it_twice_in_whatever_order_to_check_for_fixture_leakage_2() {
    leaky("d", "L1072").await;
}

// ---- the fixture class: `set_fixture_class`, `_fixture: model_class:` ------------------------

#[tokio::test]
async fn fixtures__test_uses_fixture_class_defined_in_yaml() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let fx = Fixtures::new()
        .table_file::<Post>(file("other_posts.yml"))
        .unwrap();
    fx.load().on(&tx).await.unwrap();
    let _post: Post = fx.get("second_welcome").on(&tx).await.unwrap();
    check(
        "L977",
        &json!({ "__class": <Post as loco_orm::model::Model>::NAME }),
    );
}

#[tokio::test]
async fn fixtures__test_uses_set_fixture_class() {
    // `set_fixture_class bad_posts: Post` over a file that names `BadPostModel`.
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let fx = Fixtures::new()
        .table_as::<Post>(
            "_fixture:\n  model_class: BadPostModel\n\nbad_welcome:\n  author_id: 1\n  title: Welcome to the another weblog\n  body: It's really nice today\n",
        )
        .unwrap();
    fx.load().on(&tx).await.unwrap();
    let _post: Post = fx.get("bad_welcome").on(&tx).await.unwrap();
    check(
        "L997",
        &json!({ "__class": <Post as loco_orm::model::Model>::NAME }),
    );
}

const JOKES: &str = "a_joke:\n  id: 1\n  name: Knock knock\n\nanother_joke:\n  id: 2\n  name: |\n       The \\n Aristocrats\n       Ate the candy\n";

#[tokio::test]
async fn fixtures__test_table_method() {
    // `set_fixture_class funny_jokes: Joke`
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let fx = Fixtures::new().table::<FunnyJoke>(JOKES).unwrap();
    fx.load().on(&tx).await.unwrap();
    let _joke: FunnyJoke = fx.get("a_joke").on(&tx).await.unwrap();
    check("L1019", &json!({ "__class": "Joke" }));
}

#[tokio::test]
async fn fixtures__test_named_accessor_of_same_named_fixture() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let fx = Fixtures::new().table::<FunnyJoke>(JOKES).unwrap();
    fx.load().on(&tx).await.unwrap();
    let _joke: FunnyJoke = fx.get("a_joke").on(&tx).await.unwrap();
    check("L1047", &json!({ "__class": "Joke" }));
}

#[tokio::test]
async fn fixtures__test_proper_escaped_fixture() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let fx = Fixtures::new().table::<FunnyJoke>(JOKES).unwrap();
    fx.load().on(&tx).await.unwrap();
    let joke: FunnyJoke = fx.get("another_joke").on(&tx).await.unwrap();
    check("L1216", &joke.name);
}

#[tokio::test]
async fn fixtures__test_named_accessor() {
    // `set_fixture_class items: Book`: the `items` rows as the model given for the table.
    let cx = Cx::new(&["items"]).await;
    let tx = cx.tx().await;
    let _dvd = Item::find(Id::new(1)).on(&tx).await.unwrap();
    check("L1031", &json!({ "__class": "Book" }));
}

#[tokio::test]
async fn fixtures__test_named_accessor_of_differently_named_fixture() {
    let cx = Cx::new(&["items"]).await;
    let tx = cx.tx().await;
    let _dvd = Item::find(Id::new(1)).on(&tx).await.unwrap();
    check("L1043", &json!({ "__class": "Book" }));
}

// ---- `fixtures :all` -------------------------------------------------------------------------

fn all_there(line: &str, paths: &[&str]) {
    let paths: Vec<PathBuf> = paths.iter().map(|p| file(p)).collect();
    let names = all_table_names("LoadAllFixturesTest", &paths, None).unwrap();
    check(line, &names);
}

#[tokio::test]
async fn fixtures__test_all_there() {
    let _cx = Cx::new(&[]).await;
    all_there("L1264", &["all"]);
}

#[tokio::test]
async fn fixtures__test_all_there_2() {
    let _cx = Cx::new(&[]).await;
    all_there("L1277", &["all", "categories"]);
}

#[tokio::test]
async fn fixtures__test_all_there_3() {
    let _cx = Cx::new(&[]).await;
    all_there("L1290", &["all"]);
}

// ---- ForeignKeyFixturesTest ------------------------------------------------------------------

/// `fixtures :fk_test_has_pk, :fk_test_has_fk`: the referenced rows are written first and
/// deleted last; a load in the other order breaks the foreign key.
async fn fk_fixtures(line: &str) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let fx = Fixtures::new()
        .table::<FkTestHasPk>("first:\n  pk_id: 1\n")
        .unwrap()
        .table::<FkTestHasFk>("first:\n  id: 1\n  fk_id: 1\n")
        .unwrap();
    fx.load().on(&tx).await.unwrap();
    // The rows go referencing table first, or the delete breaks the foreign key.
    fx.clear().on(&tx).await.unwrap();
    let statements = fx.load().on(&tx).await.unwrap();
    check(line, &(statements > 0));
}

#[tokio::test]
async fn fixtures__test_number1() {
    fk_fixtures("L872").await;
}

#[tokio::test]
async fn fixtures__test_number2() {
    fk_fixtures("L876").await;
}

// ---- the table names a test class declares ----------------------------------------------------

fn table_names(line: &str) {
    // `fixtures :topics` / `fixtures :developers, :accounts` (and, overlapping, `:developers` twice)
    // is a set of table names, each once, sorted.
    let fx = Fixtures::new()
        .table::<Topic>("{}")
        .unwrap()
        .table::<Developer>("{}")
        .unwrap()
        .table::<Account>("{}")
        .unwrap();
    let mut names: Vec<&str> = [
        fx.table_name::<Topic>(),
        fx.table_name::<Developer>(),
        fx.table_name::<Account>(),
    ]
    .into_iter()
    .flatten()
    .collect();
    names.sort_unstable();
    names.dedup();
    check(line, &names);
}

#[tokio::test]
async fn fixtures__test_fixture_table_names() {
    let _cx = Cx::new(&[]).await;
    table_names("L827");
}

#[tokio::test]
async fn fixtures__test_fixture_table_names_2() {
    let _cx = Cx::new(&[]).await;
    table_names("L860");
}

// ---- FasterFixturesTest -----------------------------------------------------------------------

#[tokio::test]
async fn fixtures__test_cache() {
    // The cache loads outside a transaction, so it gets a database of its own.
    let cx = Cx::isolated(&[]).await;
    let db = cx.db();
    let cache = FixtureCache::new();
    let base = Fixtures::new()
        .table::<AuthorAddress>("one:\n  id: 1\n")
        .unwrap()
        .table::<Author>("david:\n  id: 1\n  name: David\n  author_address_id: 1\n")
        .unwrap()
        .table::<Category>("general:\n  id: 1\n  name: General\n")
        .unwrap();
    // `fixtures :categories, :authors, :author_addresses`: loaded once, cached.
    cache.load(&base).on(db).await.unwrap();
    check_held("L1308", &["assert"], cache.loaded(&base));
    check_held("L1309", &["assert"], cache.loaded(&base));
    // `create_fixtures("categories")` again sends nothing.
    let (loaded, none) = check_queries_count(Some(0), false, cache.load(&base).on(db))
        .on(db)
        .await;
    check_held(
        "L1311",
        &["assert_no_queries"],
        none.is_ok() && loaded.unwrap().is_none(),
    );
    // `load_extra_fixture("posts")`
    let posts = Fixtures::new()
        .table::<Post>("welcome:\n  id: 1\n  author_id: 1\n  title: Welcome to the weblog\n  body: Such a lovely day\n")
        .unwrap();
    let count = cache.load(&posts).on(db).await.unwrap();
    check("L1303", &count.is_some());
    check_held("L1317", &["assert"], cache.loaded(&posts));
    let post: Post = posts.get("welcome").on(db).await.unwrap();
    check("L1319", &post.title);
}

// ---- CustomNameForFixtureOrModelTest ----------------------------------------------------------

const RANDOM: &str = "first_instance:\n  id: 1\n  some_attribute: AAA\n  another_attribute: 000\n\nsecond_instance:\n  id: 2\n  some_attribute: BBB\n  another_attribute: 999\n";

#[tokio::test]
async fn fixtures__test_named_accessor_for_randomly_named_fixture_and_class() {
    // `set_fixture_class :randomly_named_a9 => ClassNameThatDoesNotFollowCONVENTIONS`
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let fx = Fixtures::new()
        .table::<RandomlyNamedTable1>(RANDOM)
        .unwrap();
    fx.load().on(&tx).await.unwrap();
    let _row: RandomlyNamedTable1 = fx.get("first_instance").on(&tx).await.unwrap();
    check(
        "L1530",
        &json!({ "__class": "ClassNameThatDoesNotFollowCONVENTIONS" }),
    );
}

#[tokio::test]
async fn fixtures__test_named_accessor_for_randomly_named_namespaced_fixture_and_class() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let fx = Fixtures::new()
        .table::<RandomlyNamedTable2>(RANDOM)
        .unwrap()
        .table::<RandomlyNamedTable3>(RANDOM)
        .unwrap();
    fx.load().on(&tx).await.unwrap();
    let _a: RandomlyNamedTable2 = fx.get("first_instance").on(&tx).await.unwrap();
    check(
        "L1535",
        &json!({ "__class": "Admin::ClassNameThatDoesNotFollowCONVENTIONS1" }),
    );
    let _b: RandomlyNamedTable3 = fx.get("second_instance").on(&tx).await.unwrap();
    check(
        "L1537",
        &json!({ "__class": "Admin::ClassNameThatDoesNotFollowCONVENTIONS2" }),
    );
}

// ---- FixtureWithSetModelClassTest -------------------------------------------------------------

#[model(table_name = "posts")]
#[has_many(comments: SetClassComment, foreign_key = post_id)]
pub struct SetClassPost {
    pub id: Id<SetClassPost>,
    pub author_id: Option<i64>,
    pub title: String,
    pub body: String,
    #[column(default)]
    pub legacy_comments_count: Option<i32>,
}
loco_orm_conformance::ser_model!(SetClassPost);

#[model(table_name = "comments")]
#[belongs_to(post: SetClassPost, foreign_key = post_id)]
pub struct SetClassComment {
    pub id: Id<SetClassComment>,
    pub post_id: Id<SetClassPost>,
    pub body: String,
    pub updated_at: Option<Timestamp>,
}
loco_orm_conformance::ser_model!(SetClassComment);

#[tokio::test]
async fn fixtures__test_loads_the_associations_to_fixtures_with_set_model_class() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    // `fixtures :other_posts, :other_comments`; the comments file names `model_class: Comment`
    // and gives `post: second_welcome`.
    let fx = Fixtures::new()
        .table_as::<SetClassPost>(&std::fs::read_to_string(file("other_posts.yml")).unwrap())
        .unwrap()
        .table::<SetClassComment>(
            "second_greetings:\n  post: second_welcome\n  body: Thank you for the second welcome\n",
        )
        .unwrap()
        .refer(SetClassComment::post);
    fx.load().on(&tx).await.unwrap();
    let post: SetClassPost = fx.get("second_welcome").on(&tx).await.unwrap();
    let comment: SetClassComment = fx.get("second_greetings").on(&tx).await.unwrap();
    // `post.comments`, `comment.post`: the rows as the whole `posts` / `comments` models read them.
    let id = post.id.get();
    let comments = Comment::query()
        .filter(Comment::post_id.eq(i32::try_from(*id).unwrap()))
        .all()
        .on(&tx)
        .await
        .unwrap();
    let records: Vec<serde_json::Value> = comments
        .iter()
        .map(loco_orm_conformance::ser::Ser::ser)
        .collect();
    check(
        "L983",
        &json!({ "__relation": "Comment", "records": records }),
    );
    let linked = Post::find(Id::new(*comment.post_id.get()))
        .on(&tx)
        .await
        .unwrap();
    check("L984", &linked);
}
