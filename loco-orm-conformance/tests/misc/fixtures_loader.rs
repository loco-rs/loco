//! `fixtures_test.rb`: loading fixtures and reading them back (unit XA, D2008). `create_fixtures` is
//! `Fixtures::load` in the test's transaction, and the accessor `topics` with no argument is
//! `Fixtures::all`.
use std::path::PathBuf;

use loco_orm::fixtures::Fixtures;
use loco_orm_conformance::models::{Aircraft, Binary, Course, Organization, Task, Topic};
use loco_orm_conformance::oracle;
use loco_orm_conformance::prelude::*;

fn file(name: &str) -> PathBuf {
    oracle::root().join("tests/fixture_files").join(name)
}

/// `create_fixtures(name)`: the set of a file, written to the database.
async fn loaded<M: Model>(name: &str, tx: &Transaction<'_>) -> Fixtures {
    let fixtures = Fixtures::new().table_file::<M>(file(name)).unwrap();
    fixtures.load().on(tx).await.unwrap();
    fixtures
}

#[tokio::test]
async fn fixtures__test_attributes() {
    let _cx = Cx::new(&[]).await;
    let fx = Fixtures::new()
        .table_file::<Topic>(file("topics.yml"))
        .unwrap();
    let raw = |label: &str, column: &str| fx.raw_value::<Topic>(label, column);
    check(
        "L385",
        &raw("first", "title").and_then(|v| v.as_str().map(str::to_owned)),
    );
    // `topics["second"]["author_email_address"]` is nil: the column is not in the fixture.
    check(
        "L386",
        &raw("second", "author_email_address").and_then(|v| v.as_str().map(str::to_owned)),
    );
}

#[tokio::test]
async fn fixtures__test_no_args_returns_all() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let fx = loaded::<Topic>("topics.yml", &tx).await;
    // `topics`: every row of the set, in the order of the file.
    let all_topics: Vec<Topic> = fx.all().on(&tx).await.unwrap();
    check("L391", &all_topics.len());
    check("L392", &all_topics.first().map(|t| t.title.clone()));
    check("L393", &all_topics.last().map(|t| t.id));
}

#[tokio::test]
async fn fixtures__test_no_args_record_returns_all_without_array() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let fx = Fixtures::new()
        .table::<Binary>("flowers:\n  id: 1\nbinary_helper:\n  id: 2\n")
        .unwrap();
    fx.load().on(&tx).await.unwrap();
    // `assert_kind_of Array` (L398) is the type of `all`.
    let binaries: Vec<Binary> = fx.all().on(&tx).await.unwrap();
    check("L399", &binaries.len());
}

#[tokio::test]
async fn fixtures__test_insert_with_datetime() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    loaded::<Task>("tasks.yml", &tx).await;
    check("L477", &Task::find(Id::new(1)).on(&tx).await);
}

#[tokio::test]
async fn fixtures__test_insert_with_default_function() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    // `create_fixtures("aircrafts")`: the row that leaves `manufactured_at` out gets the column's
    // `DEFAULT CURRENT_TIMESTAMP`.
    Fixtures::new()
        .table_file::<Aircraft>(file("aircrafts.yml"))
        .unwrap()
        .load()
        .on(&tx)
        .await
        .unwrap();
    let a = Aircraft::find_by(Aircraft::name.eq("boeing-with-no-manufactured-at"))
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    // `assert_in_delta Time.now, aircraft.manufactured_at, 1.1`
    oracle::check_in_delta(
        "L484",
        chrono::Utc::now().naive_utc(),
        a.manufactured_at.unwrap(),
        1.1,
    );
}

#[tokio::test]
async fn fixtures__test_insert_with_default_value() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    loaded::<Aircraft>("aircrafts.yml", &tx).await;
    let aircraft = Aircraft::find_by(Aircraft::name.eq("boeing-with-no-wheels"))
        .on(&tx)
        .await
        .required()
        .unwrap();
    check("L491", &aircraft.wheels_count);
}

#[tokio::test]
async fn fixtures__test_create_fixtures() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let fixtures = loaded::<Organization>("organizations.yml", &tx).await;
    let found = Organization::find_by(Organization::name.eq("No Such Agency"))
        .on(&tx)
        .await
        .unwrap();
    check("L365", &found);
    // `fixtures.detect { |f| f.name == "organizations" }`
    check_held(
        "L366",
        &["assert"],
        fixtures.table_name::<Organization>() == Some("organizations"),
    );
}

#[tokio::test]
async fn fixtures__test_create_symbol_fixtures() {
    // The set is named by the table of its model (`courses`); Rails names it by its file (`collections`).
    if known_gap(oracle::Dialect::Sqlite, "fixture-set-names")
        || known_gap(oracle::Dialect::Postgres, "fixture-set-names")
    {
        return;
    }
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let fixtures = loaded::<Course>("collections.yml", &tx).await;
    let found = Course::find_by(Course::name.eq("Collection"))
        .on(&tx)
        .await
        .unwrap();
    check("L379", &found);
    check_held(
        "L380",
        &["assert"],
        fixtures.table_name::<Course>() == Some("collections"),
    );
}

#[tokio::test]
async fn fixtures__test_binary_in_fixtures() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    // `fixtures :binaries`: `data: <%= binary(ASSETS_ROOT + "/flowers.jpg") %>` and a literal
    // `!binary` block, both the bytes of `flowers.jpg`.
    let assets = oracle::root().join("tests/at_types/assets");
    let fx = Fixtures::new()
        .with_template(move |expr| {
            let path = expr
                .strip_prefix("binary(ASSETS_ROOT + \"/")
                .and_then(|s| s.strip_suffix("\")"))
                .ok_or_else(|| loco_orm::Error::Configuration(format!("unexpected ERB: {expr}")))?;
            loco_orm::fixtures::binary(assets.join(path))
        })
        .table_file::<Binary>(file("binaries.yml"))
        .unwrap();
    fx.load().on(&tx).await.unwrap();
    let flowers: Binary = fx.get("flowers").on(&tx).await.unwrap();
    let helper: Binary = fx.get("binary_helper").on(&tx).await.unwrap();
    check("L596", &flowers.data);
    check("L597", &helper.data);
}

#[tokio::test]
async fn fixtures__test_broken_yaml_exception() {
    let _cx = Cx::new(&[]).await;
    let dir = std::env::temp_dir().join(format!("xa_broken_yaml_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("foo.yml");
    std::fs::write(&path, "a: : ").unwrap();
    let r = Fixtures::new().table_file::<Topic>(&path).map(|_| ());
    std::fs::remove_dir_all(&dir).ok();
    check_err("L355", &r);
}

// `FixturesResetPkSequenceTest` (`fixtures_test.rb:706`): PostgreSQL only (Rails guards the class
// with `respond_to?(:reset_pk_sequence!)`); the manifest rows say `dialects = ["postgres"]`.

async fn reset_then_save(tx: &loco_orm::Transaction<'_>, which: usize) -> i64 {
    use loco_orm_conformance::models::{Account, Company};
    match which {
        0 => {
            Account::query()
                .all_rows()
                .delete_all()
                .on(tx)
                .await
                .unwrap();
            tx.schema().reset_pk_sequence("accounts").await.unwrap();
            Account::new()
                .set(Account::credit_limit, 50)
                .create()
                .on(tx)
                .await
                .unwrap()
                .id
                .get()
                .to_owned()
        }
        1 => {
            Company::query()
                .all_rows()
                .delete_all()
                .on(tx)
                .await
                .unwrap();
            tx.schema().reset_pk_sequence("companies").await.unwrap();
            Company::new()
                .set(Company::name, "RoR Consulting")
                .create()
                .on(tx)
                .await
                .unwrap()
                .id
                .get()
                .to_owned()
        }
        _ => {
            Course::query()
                .all_rows()
                .delete_all()
                .on(tx)
                .await
                .unwrap();
            tx.schema().reset_pk_sequence("courses").await.unwrap();
            Course::new()
                .set(Course::name, "Test")
                .create()
                .on(tx)
                .await
                .unwrap()
                .id
                .get()
                .to_owned()
        }
    }
}

#[tokio::test]
async fn fixtures__test_resets_to_min_pk_with_specified_pk_and_sequence() {
    let cx = Cx::new(&[]).await;
    if oracle::rails_skipped() {
        return;
    }
    let tx = cx.tx().await;
    for which in 0..3 {
        check("L725", &reset_then_save(&tx, which).await);
    }
}

#[tokio::test]
async fn fixtures__test_resets_to_min_pk_with_default_pk_and_sequence() {
    let cx = Cx::new(&[]).await;
    if oracle::rails_skipped() {
        return;
    }
    let tx = cx.tx().await;
    for which in 0..3 {
        check("L736", &reset_then_save(&tx, which).await);
    }
}

#[tokio::test]
async fn fixtures__test_create_fixtures_resets_sequences_when_not_cached() {
    use loco_orm_conformance::models::{Account, Company};
    // `create_fixtures(table)` is the harness's `fixtures :table`; the new row must get max + 1.
    let cx = Cx::new(&["accounts", "companies"]).await;
    if oracle::rails_skipped() {
        return;
    }
    let tx = cx.tx().await;
    // The generated `courses` set carries labels only (`college: FIU` is not loadable by the
    // oracle), so the table is loaded from Rails' own YAML.
    Fixtures::new()
        .table_file::<loco_orm_conformance::models::College>(file("colleges.yml"))
        .unwrap()
        .table_file::<CollegeCourse>(file("courses.yml"))
        .unwrap()
        .refer(CollegeCourse::college)
        .load()
        .on(&tx)
        .await
        .unwrap();
    let max = |ids: Vec<i64>| ids.into_iter().max().unwrap_or(0);
    let _a = max(Account::query()
        .all()
        .on(&tx)
        .await
        .unwrap()
        .iter()
        .map(|r| *r.id.get())
        .collect());
    let _c = max(Company::query()
        .all()
        .on(&tx)
        .await
        .unwrap()
        .iter()
        .map(|r| *r.id.get())
        .collect());
    let _k = max(Course::query()
        .all()
        .on(&tx)
        .await
        .unwrap()
        .iter()
        .map(|r| *r.id.get())
        .collect());
    let ai = *Account::new()
        .set(Account::credit_limit, 50)
        .create()
        .on(&tx)
        .await
        .unwrap()
        .id
        .get();
    check("L749", &ai);
    let ci = *Company::new()
        .set(Company::name, "RoR Consulting")
        .create()
        .on(&tx)
        .await
        .unwrap()
        .id
        .get();
    check("L749", &ci);
    let ki = *Course::new()
        .set(Course::name, "Test")
        .create()
        .on(&tx)
        .await
        .unwrap()
        .id
        .get();
    check("L749", &ki);
}

/// Rails' `Course` (`belongs_to :college`), which the generated model leaves out.
#[model(table_name = "courses")]
#[belongs_to(college: loco_orm_conformance::models::College, foreign_key = college_id)]
pub struct CollegeCourse {
    pub id: Id<CollegeCourse>,
    pub name: String,
    pub college_id: Option<Id<loco_orm_conformance::models::College>>,
}
