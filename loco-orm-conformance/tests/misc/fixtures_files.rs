//! `fixtures_test.rb`: reading fixture files (unit XN, D3300). `ActiveRecord::FixtureSet.new(nil,
//! name, Model, path)` is `Fixtures::table_file`; `create_fixtures` is `load` inside the test's
//! transaction. The YAML files are Rails' own (`tests/fixture_files/`). The messages that name
//! the Rails checkout's absolute path (`fixture is not a hash: /home/...`) are not compared; the
//! error class is. `FixtureSet` / `Fixture` objects are opaque in the traces, so those checks are
//! skips.
use std::path::PathBuf;

use loco_orm::fixtures::Fixtures;
use loco_orm_conformance::models::{Account, Category, Company, Course, Developer, Parrot, Tree};
use loco_orm_conformance::oracle;
use loco_orm_conformance::prelude::*;

fn file(name: &str) -> PathBuf {
    oracle::root().join("tests/fixture_files").join(name)
}

/// The error's text, with the fixture directory written as in the recording.
fn message_from_rails_root(read: loco_orm::Result<()>) -> String {
    let message = match read {
        Err(loco_orm::Error::Configuration(m)) => m,
        other => format!("{other:?}"),
    };
    let here = file("");
    message.replace(here.to_str().unwrap(), "/rails/activerecord/test/fixtures/")
}

#[tokio::test]
async fn fixtures__test_empty_yaml_fixture() {
    if oracle::rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let fx = Fixtures::new()
        .table_file::<Account>(file("naked/yml/accounts.yml"))
        .unwrap();
    // `refute_nil` of a FixtureSet recorded opaque: the empty file loads and registers no fixture.
    oracle::check_held("L523", &["refute_nil"], fx.labels::<Account>().is_empty());
}

#[tokio::test]
async fn fixtures__test_empty_yaml_fixture_with_a_comment_in_it() {
    if oracle::rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let fx = Fixtures::new()
        .table_file::<Company>(file("naked/yml/companies.yml"))
        .unwrap();
    oracle::check_held("L527", &["refute_nil"], fx.labels::<Company>().is_empty());
}

#[tokio::test]
async fn fixtures__test_nonexistent_fixture_file() {
    if oracle::rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let path = file("imnothere");
    // `assert_empty Dir[nonexistent_fixture_path + "*"]`
    let found: Vec<String> = std::fs::read_dir(path.parent().unwrap())
        .unwrap()
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .filter(|n| n.starts_with("imnothere"))
        .collect();
    check("L534", &found);
    check_err(
        "L536",
        &Fixtures::new()
            .table_file::<Company>(path.with_extension("yml"))
            .map(|_| ()),
    );
}

#[tokio::test]
async fn fixtures__test_dirty_dirty_yaml_file() {
    if oracle::rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let read = Fixtures::new()
        .table_file::<Course>(file("naked/yml/courses.yml"))
        .map(|_| ());
    check_err("L543", &read);
    check("L546", &message_from_rails_root(read));
}

#[tokio::test]
async fn fixtures__test_yaml_file_with_one_invalid_fixture() {
    if oracle::rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let read = Fixtures::new()
        .table_file::<Course>(file("naked/yml/courses_with_invalid_key.yml"))
        .map(|_| ());
    check_err("L551", &read);
    check("L554", &message_from_rails_root(read));
}

#[tokio::test]
async fn fixtures__test_yaml_file_with_invalid_column() {
    if oracle::rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let fx = Fixtures::new()
        .table_file::<Parrot>(file("naked/yml/parrots.yml"))
        .unwrap();
    let loaded = fx.load().on(&tx).await;
    check_err("L558", &loaded);
    let message = match loaded {
        Err(loco_orm::Error::Configuration(m)) => m,
        other => format!("{other:?}"),
    };
    check("L562", &message);
}

#[tokio::test]
async fn fixtures__test_yaml_file_with_symbol_columns() {
    if oracle::rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let fx = Fixtures::new()
        .table_file::<Tree>(file("naked/yml/trees.yml"))
        .unwrap();
    fx.load().on(&tx).await.unwrap();
    check("L568", &Tree::find(Id::new(1)).on(&tx).await.unwrap());
}

#[tokio::test]
async fn fixtures__test_omap_fixtures() {
    if oracle::rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let fx = Fixtures::new()
        .table_file::<Category>(file("categories_ordered.yml"))
        .unwrap();
    // Two `assert_equal` per fixture, each followed by the `assert` it makes. The trace holds the
    // first 50 of the block's assertions: the names of 13 fixtures and the values of 12.
    let labels = fx.labels::<Category>();
    let name = |label: &str| {
        let name = fx.raw_value::<Category>(label, "name");
        name.and_then(|v| v.as_str().map(str::to_owned))
    };
    for (i, label) in labels.iter().take(13).enumerate() {
        check(&format!("L572#0/{}:assert_equal", 4 * i), label);
        if i < 12 {
            check(&format!("L572#0/{}:assert_equal", 4 * i + 2), &name(label));
        }
    }
    let held = labels.iter().enumerate().all(|(i, label)| {
        *label == format!("fixture_no_{i}") && name(label) == Some(format!("Category {i}"))
    });
    check_held(
        "L572",
        &["assert_nothing_raised"],
        held && labels.len() == 100,
    );
}

#[tokio::test]
async fn fixtures__test_erb_in_fixtures() {
    if oracle::rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    // `developers.yml` names the `shared_computers` of a developer, which this model has.
    use loco_orm_conformance::ar::assoc::xo::Developer;
    let fx = Fixtures::new()
        .table_file::<Developer>(file("developers.yml"))
        .unwrap()
        .habtm(Developer::shared_computers);
    fx.load().on(&tx).await.unwrap();
    let dev: Developer = fx.get("dev_5").on(&tx).await.unwrap();
    check("L519", &dev.name);
}

// A row that was `na(R14)` (unit XN, D3304): `fixture_class_names["unregistered_identifier"]` is nil.
// The registry of a fixture set is its tables; a model with none registered has no table name.
#[tokio::test]
async fn fixtures__test_fixture_class_names_returns_nil_for_unregistered_identifier() {
    let _cx = Cx::new(&[]).await;
    let fixtures = Fixtures::new();
    check("L1610", &fixtures.table_name::<Developer>());
}
