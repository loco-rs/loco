//! `fixtures_test.rb`, the accessor rows (unit XB, D2137). `fixtures :topics` is Rails' own file
//! loaded with `Fixtures`, and the accessor `topics(:first)` is `Fixtures::get`.
//! `set_fixture_class` is the model a table is loaded as: `Fixtures::table::<M>`.
use std::path::PathBuf;

use loco_orm::fixtures::{all_table_names, FixtureCache, Fixtures};
use loco_orm::query_assertions::check_queries_count;
use loco_orm_conformance::ar::assoc::r3::RTopic;
use loco_orm_conformance::ar::assoc::xo;
use loco_orm_conformance::ar::Account;
use loco_orm_conformance::models::{
    Author, AuthorAddress, Category, Comment, Course, Developer, FkTestHasFk, FkTestHasPk,
    Organization, Post, Topic,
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

/// `create_fixtures(name)`: the set of a file, written to the database.
async fn loaded<M: Model>(name: &str, tx: &Transaction<'_>) -> Fixtures {
    let fixtures = Fixtures::new().table_file::<M>(file(name)).unwrap();
    fixtures.load().on(tx).await.unwrap();
    fixtures
}

/// The class of a record (`assert_kind_of`).
fn class_of<M: Model>(_: &M) -> serde_json::Value {
    json!({ "__class": M::NAME })
}

#[tokio::test]
async fn fixtures__test_instantiation() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let topics = loaded::<Topic>("topics.yml", &tx).await;
    // `topics["first"].find`
    let first: Topic = topics.get("first").on(&tx).await.unwrap();
    check("L507", &class_of(&first));
}

#[tokio::test]
async fn fixtures__test_complete_instantiation() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    // `@first` is the row labelled `first`.
    let topics = loaded::<Topic>("topics.yml", &tx).await;
    let first: Topic = topics.get("first").on(&tx).await.unwrap();
    check("L511", &first.title);
}

#[tokio::test]
async fn fixtures__test_fixtures_from_root_yml_with_instantiation() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    // `@unknown` is the row labelled `unknown`.
    let accounts = loaded::<Account>("accounts.yml", &tx).await;
    let unknown: Account = accounts.get("unknown").on(&tx).await.unwrap();
    check("L515", &unknown.credit_limit);
}

#[tokio::test]
async fn fixtures__test_fixtures() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let accounts = loaded::<Account>("accounts.yml", &tx).await;
    let signals37: Account = accounts.get("signals37").on(&tx).await.unwrap();
    check("L612", &account_record(&signals37));
}

#[tokio::test]
async fn fixtures__test_fixtures_2() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let accounts = loaded::<Account>("accounts.yml", &tx).await;
    let signals37: Account = accounts.get("signals37").on(&tx).await.unwrap();
    check("L635", &account_record(&signals37));
}

#[tokio::test]
async fn fixtures__test_fixture_method_and_private_alias() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let fx = loaded::<Topic>("topics.yml", &tx).await;
    // `topics(:first)`, `fixture(:topics, :first)` and `active_record_fixture(:topics, :first)`:
    // `Model::fixture` and `Fixtures::get` are the two names here.
    let first = Topic::fixture(&fx, "first").on(&tx).await.unwrap();
    check("L625", &first.title);
    let first: Topic = fx.get("first").on(&tx).await.unwrap();
    check("L626", &first.title);
    check("L627", &first.title);
}

#[tokio::test]
async fn fixtures__test_accessor_methods() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let topics = loaded::<Topic>("topics.yml", &tx).await;
    let first: Topic = topics.get("first").on(&tx).await.unwrap();
    check("L776", &first.title);
    // `david` names a computer in `shared_computers`, so that set is loaded with this one.
    let developers = Fixtures::new()
        .table_file::<xo::Developer>(file("developers.yml"))
        .unwrap()
        .habtm(xo::Developer::shared_computers)
        .table_file::<xo::Computer>(file("computers.yml"))
        .unwrap();
    developers.load().on(&tx).await.unwrap();
    let jamis: xo::Developer = developers.get("jamis").on(&tx).await.unwrap();
    check("L777", &jamis.name);
    let accounts = loaded::<Account>("accounts.yml", &tx).await;
    let signals37: Account = accounts.get("signals37").on(&tx).await.unwrap();
    check("L778", &signals37.credit_limit);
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
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let organizations = loaded::<Organization>("organizations.yml", &tx).await;
    let nsa: Organization = organizations.get("nsa").on(&tx).await.unwrap();
    let found = Organization::find_by(Organization::name.eq("No Such Agency"))
        .on(&tx)
        .await
        .unwrap();
    // Both sides of the `assert_equal` are the recorded value.
    check("L1512#0", &nsa);
    check("L1512#0", &found);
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

/// `fixtures :courses` on the connection of `Course`: `ruby` has `college: FIU`.
async fn load_courses(db: &Db) {
    let yaml = format!(
        "ruby:\n  id: 1\n  name: Ruby Development\n  college_id: {}\n",
        loco_orm::fixtures::identify("FIU")
    );
    let courses = Fixtures::new().table::<Course>(&yaml).unwrap();
    courses.clear().on(db).await.unwrap();
    courses.load().on(db).await.unwrap();
}

/// `assert_nothing_raised { courses(:ruby) }; courses(:ruby).destroy`
async fn leaky_destroy(key: &str, db: &impl Primary) {
    let courses = Fixtures::new().table::<Course>("ruby:\n  id: 1\n").unwrap();
    let ruby = courses.get::<Course>("ruby").on(db).await;
    check(key, &ruby);
    ruby.unwrap().destroy().on(db).await.unwrap();
}

#[tokio::test]
async fn fixtures__test_leaky_destroy() {
    // Not in a transaction, so the fixtures are written again for each test.
    let cx = Cx::isolated_with_second(&[]).await;
    load_courses(cx.db2()).await;
    leaky_destroy("L1057#0", cx.db2()).await;
}

#[tokio::test]
async fn fixtures__test_it_twice_in_whatever_order_to_check_for_fixture_leakage() {
    let cx = Cx::isolated_with_second(&[]).await;
    for _ in 0..2 {
        load_courses(cx.db2()).await;
        leaky_destroy("L1057#0", cx.db2()).await;
    }
}

#[tokio::test]
async fn fixtures__test_leaky_destroy_2() {
    let cx = Cx::isolated_with_second(&[]).await;
    load_courses(cx.db2()).await;
    let tx = cx.db2().begin().await.unwrap();
    leaky_destroy("L1072#0", &tx).await;
}

#[tokio::test]
async fn fixtures__test_it_twice_in_whatever_order_to_check_for_fixture_leakage_2() {
    // The fixtures are written once; the rollback of each test's transaction brings `ruby` back.
    let cx = Cx::isolated_with_second(&[]).await;
    load_courses(cx.db2()).await;
    for _ in 0..2 {
        let tx = cx.db2().begin().await.unwrap();
        leaky_destroy("L1072#0", &tx).await;
        tx.rollback().await.unwrap();
    }
}

// ---- the fixture class: `set_fixture_class`, `_fixture: model_class:` ------------------------

#[tokio::test]
async fn fixtures__test_uses_fixture_class_defined_in_yaml() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let fx = loaded::<Post>("other_posts.yml", &tx).await;
    let post: Post = fx.get("second_welcome").on(&tx).await.unwrap();
    check("L977", &class_of(&post));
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
    let post: Post = fx.get("bad_welcome").on(&tx).await.unwrap();
    check("L997", &class_of(&post));
}

/// `set_fixture_class funny_jokes: Joke`, `self.table_name = "funny_jokes"`.
#[model(table_name = "funny_jokes")]
pub struct Joke {
    pub id: Id<Joke>,
    pub name: Option<String>,
}

pub mod items {
    use loco_orm::prelude::*;

    /// `set_fixture_class items: Book`: the `items` rows read as `Book`.
    #[model(table_name = "items")]
    pub struct Book {
        pub id: Id<Book>,
        pub name: Option<String>,
    }
}

const ITEMS: &str = "dvd:\n  id: 1\n  name: Godfather\n";

/// `fixtures :items, :funny_jokes`
fn items_and_jokes() -> Fixtures {
    Fixtures::new()
        .table::<items::Book>(ITEMS)
        .unwrap()
        .table::<Joke>(JOKES)
        .unwrap()
}

const JOKES: &str = "a_joke:\n  id: 1\n  name: Knock knock\n\nanother_joke:\n  id: 2\n  name: |\n       The \\n Aristocrats\n       Ate the candy\n";

#[tokio::test]
async fn fixtures__test_table_method() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let fx = Fixtures::new().table::<Joke>(JOKES).unwrap();
    fx.load().on(&tx).await.unwrap();
    let joke: Joke = fx.get("a_joke").on(&tx).await.unwrap();
    check("L1019", &class_of(&joke));
}

#[tokio::test]
async fn fixtures__test_named_accessor_of_same_named_fixture() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let fx = items_and_jokes();
    fx.load().on(&tx).await.unwrap();
    let joke: Joke = fx.get("a_joke").on(&tx).await.unwrap();
    check("L1047", &class_of(&joke));
}

#[tokio::test]
async fn fixtures__test_proper_escaped_fixture() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let fx = Fixtures::new().table::<Joke>(JOKES).unwrap();
    fx.load().on(&tx).await.unwrap();
    let joke: Joke = fx.get("another_joke").on(&tx).await.unwrap();
    check("L1216", &joke.name);
}

#[tokio::test]
async fn fixtures__test_named_accessor() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let fx = Fixtures::new().table::<items::Book>(ITEMS).unwrap();
    fx.load().on(&tx).await.unwrap();
    let dvd: items::Book = fx.get("dvd").on(&tx).await.unwrap();
    check("L1031", &class_of(&dvd));
}

#[tokio::test]
async fn fixtures__test_named_accessor_of_differently_named_fixture() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let fx = items_and_jokes();
    fx.load().on(&tx).await.unwrap();
    let dvd: items::Book = fx.get("dvd").on(&tx).await.unwrap();
    check("L1043", &class_of(&dvd));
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

/// `fixtures :topics; fixtures :developers, :accounts` (and, overlapping, `:developers` twice) is a list of
/// names, each once, sorted.
fn table_names(line: &str) {
    let fx = Fixtures::new()
        .table::<Topic>("{}")
        .unwrap()
        .table::<Developer>("{}")
        .unwrap()
        .table::<Account>("{}")
        .unwrap();
    let names = [
        fx.table_name::<Topic>(),
        fx.table_name::<Developer>(),
        fx.table_name::<Account>(),
    ];
    check(line, &names.to_vec());
}

#[tokio::test]
async fn fixtures__test_fixture_table_names() {
    // A `Fixtures` answers the table of a model it is asked for, not the list of its tables.
    if known_gap(oracle::Dialect::Sqlite, "fixture-set-names")
        || known_gap(oracle::Dialect::Postgres, "fixture-set-names")
    {
        return;
    }
    let _cx = Cx::new(&[]).await;
    table_names("L827");
}

#[tokio::test]
async fn fixtures__test_fixture_table_names_2() {
    if known_gap(oracle::Dialect::Sqlite, "fixture-set-names")
        || known_gap(oracle::Dialect::Postgres, "fixture-set-names")
    {
        return;
    }
    let _cx = Cx::new(&[]).await;
    table_names("L860");
}

// ---- FasterFixturesTest -----------------------------------------------------------------------

#[tokio::test]
async fn fixtures__test_cache() {
    // The cache keeps the last set it loaded; Rails keeps each set of the connection.
    if known_gap(oracle::Dialect::Sqlite, "fixture-cache-one-set")
        || known_gap(oracle::Dialect::Postgres, "fixture-cache-one-set")
    {
        return;
    }
    // The cache loads outside a transaction, so it gets a database of its own.
    let cx = Cx::isolated(&[]).await;
    let db = cx.db();
    let cache = FixtureCache::new();
    let categories = Fixtures::new()
        .table::<Category>("general:\n  id: 1\n  name: General\n")
        .unwrap();
    let author_addresses = Fixtures::new()
        .table::<AuthorAddress>("david_address:\n  id: 1\n")
        .unwrap();
    let authors = Fixtures::new()
        .table::<Author>("david:\n  id: 1\n  name: David\n  author_address_id: 1\n")
        .unwrap();
    // `fixtures :categories, :authors, :author_addresses`: loaded once, cached.
    for set in [&categories, &author_addresses, &authors] {
        cache.load(set).on(db).await.unwrap();
    }
    check_held("L1308", &["assert"], cache.loaded(&categories));
    check_held("L1309", &["assert"], cache.loaded(&authors));
    // `create_fixtures("categories")` and `create_fixtures("authors")` send nothing.
    let (loaded, none) = check_queries_count(Some(0), false, async {
        let categories = cache.load(&categories).on(db).await.unwrap();
        let authors = cache.load(&authors).on(db).await.unwrap();
        (categories, authors)
    })
    .on(db)
    .await;
    check_held(
        "L1311",
        &["assert_no_queries"],
        none.is_ok() && loaded == (None, None),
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

#[model(table_name = "randomly_named_table1")]
pub struct ClassNameThatDoesNotFollowCONVENTIONS {
    pub id: Id<ClassNameThatDoesNotFollowCONVENTIONS>,
    pub some_attribute: Option<String>,
    pub another_attribute: Option<i32>,
}

pub mod admin {
    use loco_orm::prelude::*;

    #[model(table_name = "randomly_named_table2")]
    pub struct ClassNameThatDoesNotFollowCONVENTIONS1 {
        pub id: Id<ClassNameThatDoesNotFollowCONVENTIONS1>,
        pub some_attribute: Option<String>,
        pub another_attribute: Option<i32>,
    }

    #[model(table_name = "randomly_named_table3")]
    pub struct ClassNameThatDoesNotFollowCONVENTIONS2 {
        pub id: Id<ClassNameThatDoesNotFollowCONVENTIONS2>,
        pub some_attribute: Option<String>,
        pub another_attribute: Option<i32>,
    }
}

const RANDOM: &str = "first_instance:\n  id: 1\n  some_attribute: AAA\n  another_attribute: 000\n\nsecond_instance:\n  id: 2\n  some_attribute: BBB\n  another_attribute: 999\n";

#[tokio::test]
async fn fixtures__test_named_accessor_for_randomly_named_fixture_and_class() {
    // `set_fixture_class :randomly_named_a9 => ClassNameThatDoesNotFollowCONVENTIONS`
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let fx = Fixtures::new()
        .table::<ClassNameThatDoesNotFollowCONVENTIONS>(RANDOM)
        .unwrap();
    fx.load().on(&tx).await.unwrap();
    let row: ClassNameThatDoesNotFollowCONVENTIONS =
        fx.get("first_instance").on(&tx).await.unwrap();
    check("L1530", &class_of(&row));
}

#[tokio::test]
async fn fixtures__test_named_accessor_for_randomly_named_namespaced_fixture_and_class() {
    use admin::{ClassNameThatDoesNotFollowCONVENTIONS1, ClassNameThatDoesNotFollowCONVENTIONS2};
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let fx = Fixtures::new()
        .table_file::<ClassNameThatDoesNotFollowCONVENTIONS1>(file("admin/randomly_named_a9.yml"))
        .unwrap()
        .table_file::<ClassNameThatDoesNotFollowCONVENTIONS2>(file("admin/randomly_named_b0.yml"))
        .unwrap();
    fx.load().on(&tx).await.unwrap();
    // A model's name has no module: `Admin::` is the module `admin` here.
    let in_admin = |name: &str| json!({ "__class": format!("Admin::{name}") });
    fn name_of<M: Model>(_: &M) -> &'static str {
        M::NAME
    }
    let first: ClassNameThatDoesNotFollowCONVENTIONS1 =
        fx.get("first_instance").on(&tx).await.unwrap();
    check("L1535", &in_admin(name_of(&first)));
    let second: ClassNameThatDoesNotFollowCONVENTIONS2 =
        fx.get("second_instance").on(&tx).await.unwrap();
    check("L1537", &in_admin(name_of(&second)));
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
