//! `fixtures_test.rb`, the rows left after units XN, XA and XO (unit XP, D3500). Each test loads
//! Rails' own YAML (`tests/fixture_files/`) through loco-orm's `Fixtures` inside the test's
//! transaction: `create_fixtures("topics")` is `Fixtures::table_named::<Topic>(root, "topics")`
//! (Rails' `read_fixture_files`: `topics.yml` plus `topics/**/*.yml`) and `load`; Rails'
//! `FixtureSet#each` / `#table_rows` is `Fixtures::table_rows`.
use std::path::PathBuf;

use loco_orm::fixtures::{FixtureRow, Fixtures};
use loco_orm::model::Model;
use loco_orm_conformance::oracle::{
    self, check_held, check_holds, check_match, check_relation_sql,
};
use loco_orm_conformance::prelude::*;
use serde_json::{json, Value};

fn root() -> PathBuf {
    oracle::root().join("tests/fixture_files")
}

fn file(name: &str) -> PathBuf {
    root().join(name)
}

/// `ASSETS_ROOT` (`activerecord/test/assets`).
fn assets() -> PathBuf {
    oracle::root().join("tests/at_types/assets")
}

/// The ERB Rails' fixture files use outside loops: `binary(ASSETS_ROOT + "/flowers.jpg")`.
fn erb(expr: &str) -> loco_orm::Result<String> {
    let path = expr
        .strip_prefix("binary(ASSETS_ROOT + \"")
        .and_then(|s| s.strip_suffix("\")"))
        .ok_or_else(|| loco_orm::Error::Configuration(format!("unexpected ERB: {expr}")))?;
    loco_orm::fixtures::binary(assets().join(path.trim_start_matches('/')))
}

/// `create_fixtures(name)` for `M`.
fn set<M: Model>(name: &str) -> loco_orm::Result<Fixtures> {
    Fixtures::new()
        .with_template(erb)
        .table_named::<M>(root(), name)
}

/// The inline `has_and_belongs_to_many` lists a `FIXTURES` model's file uses (Rails resolves
/// every one the model declares).
trait Inline: Model {
    fn inline(fx: Fixtures) -> Fixtures {
        fx
    }
}

macro_rules! plain_inline {
    ($($m:path),*) => { $(impl Inline for $m {})* };
}

plain_inline!(
    loco_orm_conformance::ar::assoc::xp::Account,
    loco_orm_conformance::models::Binary,
    loco_orm_conformance::models::Company,
    loco_orm_conformance::models::Customer,
    loco_orm_conformance::ar::assoc::xp::DevelopersProject,
    loco_orm_conformance::models::Entrant,
    loco_orm_conformance::models::Movy,
    loco_orm_conformance::models::Project,
    loco_orm_conformance::ar::assoc::xp::Subscriber,
    loco_orm_conformance::ar::assoc::xp::Topic,
    loco_orm_conformance::models::Task
);

/// `Developer`: `has_and_belongs_to_many :shared_computers` (`developers.yml` lists them).
impl Inline for loco_orm_conformance::ar::assoc::xo::Developer {
    fn inline(fx: Fixtures) -> Fixtures {
        fx.habtm(Self::shared_computers)
    }
}

/// [`set`] with `M`'s inline lists.
fn fixtures_set<M: Inline>(name: &str) -> loco_orm::Result<Fixtures> {
    set::<M>(name).map(M::inline)
}

fn rows_json(rows: &[FixtureRow]) -> Value {
    Value::Array(
        rows.iter()
            .map(|row| Value::Object(row.iter().cloned().collect()))
            .collect(),
    )
}

// ---- FixturesTest -------------------------------------------------------------------------

/// One name of `FIXTURES`: load it (`create_fixtures(name).first`, L66), check it is the set of
/// that table (L67), and each key of each fixture as Rails' `TableRow` leaves it (L70).
async fn clean_one<M: Inline>(tx: &Transaction<'_>, name: &str, _: &mut Vec<(bool, bool)>) {
    let fx = fixtures_set::<M>(name);
    let loaded = match &fx {
        Ok(fx) => fx.load().on(tx).await.map(|_| ()),
        Err(e) => Err(loco_orm::Error::Configuration(e.to_string())),
    };
    check_holds("L66", loaded.is_ok());
    let fx = fx.unwrap();
    check_held(
        "L67",
        &["assert_kind_of"],
        fx.table_name::<M>() == Some(M::TABLE),
    );
    for row in &fx.table_rows::<M>(tx.now()).unwrap()[0].1 {
        for (key, _) in row {
            check("L70", key);
        }
    }
}

/// One more name of `create_fixtures(*FIXTURES)`: its table joins the set the one load writes.
async fn multiple_one<M: Inline>(_: &Transaction<'_>, name: &str, all: &mut Many) {
    let fx = std::mem::take(&mut all.fixtures);
    all.fixtures = M::inline(fx.table_named::<M>(root(), name).unwrap());
    all.is_set.push(|fx: &Fixtures| {
        fx.table_name::<M>() == Some(M::TABLE) && !fx.labels::<M>().is_empty()
    });
}

/// The twelve sets as one [`Fixtures`], and for each the question whether it is there.
struct Many {
    fixtures: Fixtures,
    is_set: Vec<fn(&Fixtures) -> bool>,
}

/// `FIXTURES = %w( accounts binaries companies customers developers developers_projects
/// entrants movies projects subscribers topics tasks )`, each with its model.
macro_rules! fixtures {
    ($each:ident, $tx:expr, $out:expr) => {{
        use loco_orm_conformance::ar::assoc::xo::Developer;
        use loco_orm_conformance::ar::assoc::xp::{Account, DevelopersProject, Subscriber, Topic};
        use loco_orm_conformance::models::{
            Binary, Company, Customer, Entrant, Movy, Project, Task,
        };
        $each::<Account>($tx, "accounts", $out).await;
        $each::<Binary>($tx, "binaries", $out).await;
        $each::<Company>($tx, "companies", $out).await;
        $each::<Customer>($tx, "customers", $out).await;
        $each::<Developer>($tx, "developers", $out).await;
        $each::<DevelopersProject>($tx, "developers_projects", $out).await;
        $each::<Entrant>($tx, "entrants", $out).await;
        $each::<Movy>($tx, "movies", $out).await;
        $each::<Project>($tx, "projects", $out).await;
        $each::<Subscriber>($tx, "subscribers", $out).await;
        $each::<Topic>($tx, "topics", $out).await;
        $each::<Task>($tx, "tasks", $out).await;
    }};
}

#[tokio::test]
async fn fixtures__test_clean_fixtures() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    fixtures!(clean_one, &tx, &mut Vec::new());
}

#[tokio::test]
async fn fixtures__test_multiple_clean_fixtures() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let mut all = Many {
        fixtures: Fixtures::new().with_template(erb),
        is_set: Vec::new(),
    };
    fixtures!(multiple_one, &tx, &mut all);
    let loaded = all.fixtures.load().on(&tx).await;
    check_holds("L371", loaded.is_ok_and(|rows| rows > 0));
    check_held("L372", &["assert_kind_of"], all.is_set.len() == 12);
    for is_set in all.is_set {
        check_held("L373", &["assert_kind_of"], is_set(&all.fixtures));
    }
}

#[tokio::test]
async fn fixtures__test_auto_value_on_primary_key() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let fixtures: Vec<FixtureRow> = vec![
        vec![
            ("name".into(), json!("first")),
            ("wheels_count".into(), json!(2)),
        ],
        vec![
            ("name".into(), json!("second")),
            ("wheels_count".into(), json!(3)),
        ],
    ];
    let inserted =
        loco_orm::fixtures::insert_fixtures_set(&tx, &[("aircraft", fixtures)], &["aircraft"])
            .await;
    check_holds("L341", inserted.is_ok());
    let result = loco_orm::raw::query::<(String, i64)>(
        "SELECT name, wheels_count FROM aircraft ORDER BY id",
    )
    .all()
    .on(&tx)
    .await
    .unwrap();
    let result: Vec<Value> = result
        .into_iter()
        .map(|(name, wheels)| json!({ "name": name, "wheels_count": wheels }))
        .collect();
    check("L345", &Value::Array(result));
}

#[tokio::test]
async fn fixtures__test_bulk_insert() {
    let cx = Cx::new(&[]).await;
    if oracle::rails_skipped() {
        return;
    }
    let tx = cx.tx().await;
    let fx = set::<loco_orm_conformance::models::Bulb>("bulbs").unwrap();
    let (loaded, sql) = capture(fx.load().on(&tx)).await;
    loaded.unwrap();
    let inserts = sql
        .statements
        .iter()
        .filter(|s| s.contains("INSERT"))
        .count();
    check("L93", &i64::try_from(inserts).unwrap());
}

#[tokio::test]
async fn fixtures__test_inserts() {
    use loco_orm_conformance::ar::assoc::xp::Topic;
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    set::<Topic>("topics")
        .unwrap()
        .load()
        .on(&tx)
        .await
        .unwrap();
    let first = Topic::find_by(Topic::author_name.eq("David"))
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L410", &first.title);
    let second = Topic::find_by(Topic::author_name.eq("Mary"))
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L413", &second.author_email_address);
}

#[tokio::test]
async fn fixtures__test_yml_file_in_subdirectory() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let fx = set::<t3::Category>("categories").unwrap();
    fx.load().on(&tx).await.unwrap();
    let category: t3::Category = fx.get("sub_special_1").on(&tx).await.unwrap();
    check("L583", &category.name);
    check("L584", &class_of_category(category));
}

#[tokio::test]
async fn fixtures__test_subsubdir_file_with_arbitrary_name() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let fx = set::<t3::Category>("categories").unwrap();
    fx.load().on(&tx).await.unwrap();
    let category: t3::Category = fx.get("sub_special_3").on(&tx).await.unwrap();
    check("L588", &category.name);
    check("L589", &class_of_category(category));
}

use loco_orm_conformance::ar::assoc::t3;

/// A `categories` row as its own class.
#[sti_enum(base = t3::Category, kind = t3::WhichCategory, column = type_)]
enum AnyCategory {
    #[base]
    Untyped(t3::Category),
    Category(t3::Category),
    SpecialCategory(t3::SpecialCategory),
}

/// `category.class`: the class the row was read as.
fn class_of_category(category: t3::Category) -> Value {
    let class = match AnyCategory::from_base(category).unwrap() {
        AnyCategory::Untyped(_) | AnyCategory::Category(_) => "Category",
        AnyCategory::SpecialCategory(_) => "SpecialCategory",
    };
    json!({ "__class": class })
}

#[tokio::test]
async fn fixtures__test_serialized_fixtures() {
    use loco_orm_conformance::ar::assoc::xp::TrafficLight;
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let fx = set::<TrafficLight>("traffic_lights").unwrap();
    fx.load().on(&tx).await.unwrap();
    let uk: TrafficLight = fx.get("uk").on(&tx).await.unwrap();
    check("L601", &uk.state.map(|s| s.0));
}

// ---- HasManyThroughFixture ----------------------------------------------------------------

/// `FixtureSet.new(nil, "parrots", parrot, parrots).table_rows` for the parrot model `M`.
#[allow(
    clippy::needless_pass_by_value,
    reason = "every caller passes a temporary it no longer needs"
)]
fn parrot_table_rows<M: Model>(fx: Fixtures) -> Vec<(&'static str, Vec<FixtureRow>)> {
    fx.table_rows::<M>(chrono::Utc::now()).unwrap()
}

/// `load_has_and_belongs_to_many`.
fn load_has_and_belongs_to_many() -> Vec<(&'static str, Vec<FixtureRow>)> {
    use loco_orm_conformance::ar::assoc::xp::HabtmParrot;
    parrot_table_rows::<HabtmParrot>(
        Fixtures::new()
            .table_file::<HabtmParrot>(file("parrots.yml"))
            .unwrap()
            .habtm(HabtmParrot::treasures),
    )
}

fn rows_of(tables: &[(&'static str, Vec<FixtureRow>)], table: &str) -> Value {
    tables
        .iter()
        .find(|(t, _)| *t == table)
        .map_or(Value::Null, |(_, rows)| rows_json(rows))
}

#[tokio::test]
async fn fixtures__test_has_many_through_with_join_table_name_changed_to_match_habtm_table_name() {
    use loco_orm_conformance::ar::assoc::xp::RenamedJoinParrot;
    let _cx = Cx::new(&[]).await;
    let rows = parrot_table_rows::<RenamedJoinParrot>(
        Fixtures::new()
            .table_file::<RenamedJoinParrot>(file("parrots.yml"))
            .unwrap()
            .habtm(RenamedJoinParrot::treasures),
    );
    // `assert_equal load_has_and_belongs_to_many["parrots_treasures"], rows["parrots_treasures"]`
    let habtm = load_has_and_belongs_to_many();
    check_held(
        "L671#0",
        &["assert_equal"],
        rows_of(&habtm, "parrots_treasures") == rows_of(&rows, "parrots_treasures"),
    );
    check("L671#0", &rows_of(&rows, "parrots_treasures"));
}

#[tokio::test]
async fn fixtures__test_has_many_through_with_default_table_name_on_join_table() {
    use loco_orm_conformance::ar::assoc::xp::DefaultJoinParrot;
    let _cx = Cx::new(&[]).await;
    let rows = parrot_table_rows::<DefaultJoinParrot>(
        Fixtures::new()
            .table_file::<DefaultJoinParrot>(file("parrots.yml"))
            .unwrap()
            .habtm(DefaultJoinParrot::treasures),
    );
    let habtm = load_has_and_belongs_to_many();
    check_held(
        "L689#0",
        &["assert_equal"],
        rows_of(&habtm, "parrots_treasures") == rows_of(&rows, "parrot_treasures"),
    );
    check("L689#0", &rows_of(&rows, "parrot_treasures"));
}

#[tokio::test]
async fn fixtures__test_has_and_belongs_to_many_order() {
    let _cx = Cx::new(&[]).await;
    let tables: Vec<&str> = load_has_and_belongs_to_many()
        .iter()
        .map(|(t, _)| *t)
        .collect();
    check("L693", &tables);
}

#[tokio::test]
async fn fixtures__test_inserts_with_pre_and_suffix() {
    use loco_orm_conformance::ar::assoc::xp::OtherTopic;
    use loco_orm_conformance::mig::{Mig, Sym};
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table("prefix_other_topics_suffix", |t| {
            t.id();
            t.string("title").null();
            t.string("author_name").null();
            t.string("author_email_address").null();
            t.datetime("written_on").null();
            t.time("bonus_time").null();
            t.date("last_read").null();
            t.string("content").null();
            t.boolean("approved").null().default(true);
            t.integer("replies_count").null().default(0);
            t.integer("parent_id").null();
            t.string("type").null().limit(50);
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create_table: {e}"));
    let topics = set::<OtherTopic>("other_topics").unwrap();
    topics.load().on(m.db()).await.unwrap();
    check_held(
        "L452",
        &["refute_nil"],
        !topics.labels::<OtherTopic>().is_empty(),
    );
    let first = OtherTopic::find_by(OtherTopic::author_name.eq("David"))
        .on(m.db())
        .await
        .unwrap();
    check_held("L455", &["refute_nil"], first.is_some());
    check("L456", &first.and_then(|t| t.title));
    let second = OtherTopic::find_by(OtherTopic::author_name.eq("Mary"))
        .on(m.db())
        .await
        .unwrap()
        .unwrap();
    check("L459", &second.author_email_address);
    check(
        "L461",
        &Sym::new(topics.table_name::<OtherTopic>().unwrap()),
    );
    check("L464", &Sym::new(<OtherTopic as Model>::TABLE));
}

// ---- FixturesWithForeignKeyViolationsTest -------------------------------------------------

#[tokio::test]
async fn fixtures__test_raises_fk_violations() {
    use loco_orm_conformance::ar::assoc::xp::{FkObjectToPointTo, FkPointingToNonExistentObject};
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    // `fixtures :fk_object_to_point_to`, then the file the test writes:
    // `first: { fk_object_to_point_to: one }`, a label no row has.
    let dir = std::env::temp_dir().join(format!("xp_fk_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("fk_pointing_to_non_existent_object.yml");
    std::fs::write(&path, "first:\n  fk_object_to_point_to: one\n").unwrap();
    let loaded = Fixtures::new()
        .table_file::<FkObjectToPointTo>(file("fk_object_to_point_to.yml"))
        .unwrap()
        .table_file::<FkPointingToNonExistentObject>(&path)
        .unwrap()
        .refer(FkPointingToNonExistentObject::fk_object_to_point_to)
        .load()
        .on(&tx)
        .await;
    std::fs::remove_dir_all(&dir).ok();
    check_err("L909", &loaded);
    let message = match &loaded {
        Err(e) => e.to_string(),
        Ok(_) => String::new(),
    };
    check_match(
        "L912",
        &message,
        &regex::escape(
            "Foreign key violations found in your fixture data. Ensure you aren't referring to \
             labels that don't exist on associations.",
        ),
    );
    check_match("L913", &message, "fk_pointing_to_non_existent_objects");
}

// ---- FoxyFixturesTest#test_namespaced_models ----------------------------------------------

#[tokio::test]
async fn fixtures__test_namespaced_models() {
    use loco_orm_conformance::ar::assoc::xp::{AdminAccount, AdminUser};
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    // `fixtures :"admin/accounts", :"admin/users"`; `jamis` has a `settings:` map, written as
    // the store's document.
    let fx = Fixtures::new()
        .table_file::<AdminAccount>(file("admin/accounts.yml"))
        .unwrap()
        .table_file::<AdminUser>(file("admin/users.yml"))
        .unwrap()
        .refer(AdminUser::account);
    fx.load().on(&tx).await.unwrap();
    let signals37: AdminAccount = fx.get("signals37").on(&tx).await.unwrap();
    let david: AdminUser = fx.get("david").on(&tx).await.unwrap();
    let (users, sql) = capture(signals37.related(AdminAccount::users).all().on(&tx)).await;
    let users = users.unwrap();
    check_relation_sql("L1494#0", &sql);
    check_held(
        "L1494#0",
        &["assert_includes"],
        users.iter().any(|u| u.id == david.id),
    );
    check("L1495", &i64::try_from(users.len()).unwrap());
}

// ---- SameNameDifferentDatabaseFixturesTest ------------------------------------------------

#[tokio::test]
async fn fixtures__test_fixtures_are_properly_loaded() {
    use loco_orm::fixtures::FixtureSets;
    use loco_orm_conformance::ar::assoc::xp::OtherDog;
    use loco_orm_conformance::models::Dog;
    // `fixtures :dogs, :other_dogs`: `dogs` on the primary database, `other_dogs` (model
    // `OtherDog`, table `dogs` too) on `arunit2`.
    let cx = Cx::isolated_with_second(&[]).await;
    let tx = cx.tx().await;
    let sets = FixtureSets::new()
        .on(
            "arunit",
            Fixtures::new().table_file::<Dog>(file("dogs.yml")).unwrap(),
        )
        .on(
            "arunit2",
            Fixtures::new()
                .table_file::<OtherDog>(file("other_dogs.yml"))
                .unwrap(),
        );
    // `reset_cache; create_fixtures("dogs", "other_dogs")`: each set into its own database.
    let dogs = sets.get("arunit").unwrap();
    let other_dogs = sets.get("arunit2").unwrap();
    dogs.load().on(&tx).await.unwrap();
    other_dogs.load_atomic().on(cx.db2()).await.unwrap();
    let sophie: Dog = dogs.get("sophie").on(&tx).await.unwrap();
    let lassie: OtherDog = other_dogs.get("lassie").on(cx.db2()).await.unwrap();
    let _ = (sophie, lassie);
    check("L1622", &json!({ "__class": <Dog as Model>::NAME }));
    check("L1623", &json!({ "__class": <OtherDog as Model>::NAME }));
}

// ---- CompositePkFixturesTest#test_supports_inline_habtm -----------------------------------

#[tokio::test]
async fn fixtures__test_supports_inline_habtm_2() {
    use loco_orm_conformance::ar::assoc::xp::cpk::{Post, Tag};
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    // `cpk_posts.yml`: `tags: cpk_tag_ruby_on_rails, cpk_tag_digital_product`, rows of the
    // `has_many :tags, through: :posts_tags` join model keyed by the post's `(title, author)`.
    let fx = Fixtures::new()
        .table_file::<Tag>(file("cpk_tags.yml"))
        .unwrap()
        .table_file::<Post>(file("cpk_posts.yml"))
        .unwrap()
        .habtm(Post::tags);
    fx.load().on(&tx).await.unwrap();
    // `cpk_posts(:welcome)`: `Fixtures::get_composite` reads integer keys only, so the row of a text key is looked up by
    // the two columns its fixture gives.
    let post = |label: &'static str| {
        let tx = &tx;
        let fx = &fx;
        async move {
            let text = |column| {
                fx.raw_value::<Post>(label, column)
                    .and_then(|v| v.as_str().map(str::to_owned))
                    .unwrap()
            };
            Post::query()
                .filter(Post::title.eq(text("title")))
                .filter(Post::author.eq(text("author")))
                .take()
                .on(tx)
                .await
                .unwrap()
                .unwrap()
        }
    };
    let tag = |label: &'static str| {
        let tx = &tx;
        let fx = &fx;
        async move { fx.get::<Tag>(label).on(tx).await.unwrap() }
    };
    let welcome = post("welcome").await;
    let (tags, sql) = capture(welcome.related(Post::tags).all().on(&tx)).await;
    let tags = tags.unwrap();
    let has = |t: &Tag| tags.iter().any(|x| x.id == t.id);
    check_relation_sql("L1783#0", &sql);
    check_held(
        "L1783#0",
        &["assert_includes"],
        has(&tag("cpk_tag_ruby_on_rails").await),
    );
    check_held(
        "L1784",
        &["assert_includes"],
        has(&tag("cpk_tag_digital_product").await),
    );
    check_held(
        "L1785",
        &["refute_includes"],
        !has(&tag("cpk_tag_loyal_customer").await),
    );
    let thinking = post("thinking").await;
    let tags = thinking.related(Post::tags).all().on(&tx).await.unwrap();
    // `assert_equal [cpk_tags(:cpk_tag_digital_product)], cpk_posts(:thinking).tags`: the
    // relation, compared by its loaded records.
    check(
        "L1787",
        &json!({ "__relation": "Cpk::Tag", "records": tags.ser() }),
    );
}
