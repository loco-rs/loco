//! `fixture_set/file_test.rb` (unit XN, D3300). `FixtureSet::File.open(path).to_a` is
//! `Fixtures::table_file` plus its labels and raw row values; the YAML files are Rails' own
//! (`tests/fixture_files/`). `FixtureSet::File` is `Fixtures` here, so a file that is not in
//! fixture format is an `Error::Configuration` (Rails `Fixture::FormatError`). The
//! `assert_includes` of `test_wrong_config_row` (L78, the message) and the render-context rows
//! (Ruby constants and helper methods) have no counterpart.
use std::path::PathBuf;

use loco_orm::fixtures::Fixtures;
use loco_orm_conformance::models::{Account, Developer, Post};
use loco_orm_conformance::oracle;
use loco_orm_conformance::prelude::*;

fn file(name: &str) -> PathBuf {
    oracle::root().join("tests/fixture_files").join(name)
}

fn accounts() -> Fixtures {
    Fixtures::new()
        .table_file::<Account>(file("accounts.yml"))
        .unwrap()
}

#[tokio::test]
async fn fixture_set__file__test_open() {
    if oracle::rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    check("L11", &accounts().labels::<Account>().len());
}

#[tokio::test]
async fn fixture_set__file__test_open_with_block() {
    if oracle::rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    // The block runs once and `called` is true (L20): there is no block form to call.
    check("L18", &accounts().labels::<Account>().len());
}

#[tokio::test]
async fn fixture_set__file__test_names() {
    if oracle::rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let fx = accounts();
    let mut names: Vec<String> = fx
        .labels::<Account>()
        .iter()
        .map(ToString::to_string)
        .collect();
    names.sort();
    check("L25", &names);
}

#[tokio::test]
async fn fixture_set__file__test_values() {
    if oracle::rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let fx = accounts();
    let mut ids: Vec<i64> = fx
        .labels::<Account>()
        .iter()
        .filter_map(|l| fx.raw_value::<Account>(l, "id")?.as_i64())
        .collect();
    ids.sort_unstable();
    check("L36", &ids);
}

#[tokio::test]
async fn fixture_set__file__test_erb_processing() {
    if oracle::rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let fx = Fixtures::new()
        .table_file::<Developer>(file("developers.yml"))
        .unwrap();
    let names = fx.labels::<Developer>();
    let missing: Vec<String> = (0..8)
        .map(|i| format!("dev_{}", i + 3))
        .filter(|d| !names.contains(&d.as_str()))
        .collect();
    check("L45", &missing);
}

#[tokio::test]
async fn fixture_set__file__test_empty_file() {
    if oracle::rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let fx = Fixtures::new().table::<Account>("").unwrap();
    check("L51", &fx.labels::<Account>());
}

#[tokio::test]
async fn fixture_set__file__test_wrong_fixture_format_string() {
    if oracle::rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    check_err(
        "L59",
        &Fixtures::new().table::<Account>("qwerty").map(|_| ()),
    );
}

#[tokio::test]
async fn fixture_set__file__test_wrong_fixture_format_nested() {
    if oracle::rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    check_err(
        "L67",
        &Fixtures::new().table::<Account>("one: two").map(|_| ()),
    );
}

#[tokio::test]
async fn fixture_set__file__test_wrong_config_row() {
    if oracle::rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let yaml = "---\n_fixture:\n  class_name: Foo\n";
    let read = Fixtures::new().table::<Account>(yaml).map(|_| ());
    check_err("L75", &read);
    check_held(
        "L78",
        &["assert_includes"],
        read.unwrap_err()
            .to_string()
            .contains("Invalid `_fixture` section"),
    );
}

#[tokio::test]
async fn fixture_set__file__test_removes_fixture_config_row() {
    if oracle::rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let fx = Fixtures::new()
        .table_file::<Post>(file("other_posts.yml"))
        .unwrap();
    check("L139", &fx.labels::<Post>());
}

#[tokio::test]
async fn fixture_set__file__test_extracts_model_class_from_config_row() {
    if oracle::rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let fx = Fixtures::new()
        .table_file::<Post>(file("other_posts.yml"))
        .unwrap();
    check("L145", &fx.config_model_class::<Post>());
}

#[tokio::test]
async fn fixture_set__file__test_render_context_helper() {
    if oracle::rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    // `context_class.class_eval { def fixture_helper; "Fixture helper"; end }`: the render context is the template hook.
    let fx = Fixtures::new()
        .with_template(|expr| match expr {
            "fixture_helper" => Ok("Fixture helper".to_owned()),
            other => Err(loco_orm::Error::Configuration(format!(
                "undefined local variable or method `{other}'"
            ))),
        })
        .table::<Account>("one:\n  name: <%= fixture_helper %>\n")
        .unwrap();
    let rows: Vec<(String, serde_json::Value)> = fx
        .labels::<Account>()
        .iter()
        .map(|l| {
            (
                (*l).to_owned(),
                serde_json::json!({ "name": fx.raw_value::<Account>(l, "name") }),
            )
        })
        .collect();
    check("L92", &rows);
}

#[tokio::test]
async fn fixture_set__file__test_independent_render_contexts() {
    if oracle::rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    // The first file defines `leaked_method` in its own render context; each `Fixtures` (each file) renders with a context of its own, so the
    // second file, rendered with a context that does not define the name, cannot see it.
    let defines = |expr: &str| match expr {
        "leaked_method" => Ok("leak".to_owned()),
        other => Err(loco_orm::Error::Configuration(format!(
            "undefined local variable or method `{other}'"
        ))),
    };
    let first = Fixtures::new()
        .with_template(defines)
        .table::<Account>("one:\n  name: <%= leaked_method %>\n");
    let second = Fixtures::new()
        .with_template(|expr| {
            Err(loco_orm::Error::Configuration(format!(
                "undefined local variable or method `{expr}'"
            )))
        })
        .table::<Account>("one:\n  name: <%= leaked_method %>\n");
    first.unwrap();
    check_err("L130", &second.map(|_| ()));
}
