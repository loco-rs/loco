//! `migration/foreign_key_test.rb`.
//!
//! The `ForeignKeyTest` setup creates `rockets` and `astronauts`; Rails'
//! `t.references :rocket` adds no foreign key by default, while loco-orm's
//! `references` adds one unless `.foreign_key(false)` (D76.3), so the setup
//! spells the column and index out. `connection.foreign_keys` is a raw catalog
//! read (`catalog.rs`, `catx.rs`).
//!
//! Both name a key `fk_rails_<hash>`; SQLite reports no names to Rails, so a name is
//! compared on PostgreSQL only.
use std::sync::{Arc, Mutex, PoisonError};

use crate::catx;
use loco_orm::migrate::{Migrations, Migrator, OnDelete, Schema, TableNames};
use loco_orm::reflect::{DbForeignKey, Reflect};
use loco_orm_conformance::mig::{self, Mig, Step, Sym};
use loco_orm_conformance::oracle::{self, check_passes, Dialect};
use loco_orm_conformance::prelude::*;
use serde_json::{json, Value};

async fn setup() -> Mig {
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table("rockets", |t| {
            t.id();
            t.string("name").null();
        });
        s.create_table("astronauts", |t| {
            t.id();
            t.string("name").null();
            t.bigint("rocket_id").null().index();
            t.bigint("favorite_rocket_id").null().index();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("setup: {e}"));
    m
}

/// `Rocket` and `Astronaut` under the table name affixes of one class, which are part of a model here:
/// `launch` is what each test starts with, `rocket` its `Rocket.first.name`.
macro_rules! rockets {
    ($module:ident, $prefix:tt, $suffix:tt) => {
        mod $module {
            use super::*;

            #[model(table_prefix = $prefix, table_suffix = $suffix)]
            #[has_many(astronauts: Astronaut)]
            pub struct Rocket {
                pub id: Id<Rocket>,
                pub name: Option<String>,
            }

            #[model(table_prefix = $prefix, table_suffix = $suffix)]
            #[belongs_to(rocket: Rocket)]
            pub struct Astronaut {
                pub id: Id<Astronaut>,
                pub name: Option<String>,
                pub rocket_id: Option<Id<Rocket>>,
            }

            /// `rocket = Rocket.create!(name: "myrocket"); rocket.astronauts << Astronaut.create!`
            pub async fn launch(db: &loco_orm::Db) -> loco_orm::Result<()> {
                let rocket = Rocket::new()
                    .set(Rocket::name, "myrocket")
                    .create()
                    .on(db)
                    .await?;
                let astronaut = Astronaut::new().create().on(db).await?;
                rocket
                    .assoc(Rocket::astronauts)
                    .push(&astronaut)
                    .on(db)
                    .await?;
                Ok(())
            }

            /// `Rocket.first.name`.
            pub async fn rocket(db: &loco_orm::Db) -> loco_orm::Result<Option<String>> {
                let first = Rocket::query().order(Rocket::id.asc()).first().on(db);
                Ok(first.await?.and_then(|rocket| rocket.name))
            }
        }
    };
}
rockets!(plain, "", "");
rockets!(with_prefix, "p_", "");
rockets!(with_suffix, "", "_s");

/// `ForeignKeyChangeColumnTest` and the two subclasses that run its tests again: the class to
/// read from the trace, and the `table_name_prefix` and `table_name_suffix` it sets.
const CHANGE_CLASSES: [(Option<&str>, &str, &str); 3] = [
    (None, "", ""),
    (Some("ForeignKeyChangeColumnWithPrefixTest"), "p_", ""),
    (Some("ForeignKeyChangeColumnWithSuffixTest"), "", "_s"),
];

/// What one of the classes sees after its change.
struct Changed {
    /// `foreign_keys(Astronaut.table_name)`.
    keys: Vec<catx::Fk>,
    /// `Rocket.first.name`.
    rocket: Option<String>,
}

/// Run `change` in class `class` of [`CHANGE_CLASSES`]: `CreateRocketsMigration` (`astronauts` gets
/// its key from `t.references :rocket, foreign_key: true`), one rocket with one astronaut, then
/// the change, each under the class's table name prefix or suffix.
async fn changed(m: &mut Mig, class: usize, change: fn(&mut Schema)) -> Changed {
    let (trace, prefix, suffix) = CHANGE_CLASSES[class];
    if let Some(trace) = trace {
        oracle::use_class(trace);
    }
    let version = i64::try_from(class).unwrap_or_default() * 10;
    let base = Migrations::new()
        .table_names(&TableNames::new(prefix, suffix))
        .add(
            version + 1,
            "create_rockets",
            Step::new(|s| {
                s.create_table("rockets", |t| {
                    t.id();
                    t.string("name").null();
                });
                s.create_table("astronauts", |t| {
                    t.id();
                    t.string("name").null();
                    t.references("rocket_id", "rockets")
                        .foreign_key(true)
                        .null();
                });
            }),
        );
    Migrator::new(m.db(), base.clone())
        .up()
        .await
        .unwrap_or_else(|e| panic!("CreateRocketsMigration: {e}"));
    let astronauts = format!("{prefix}astronauts{suffix}");
    let launched = match class {
        0 => plain::launch(m.db()).await,
        1 => with_prefix::launch(m.db()).await,
        _ => with_suffix::launch(m.db()).await,
    };
    launched.unwrap_or_else(|e| panic!("Rocket.create!: {e}"));
    Migrator::new(m.db(), base.add(version + 2, "change", Step::new(change)))
        .up()
        .await
        .unwrap_or_else(|e| panic!("change: {e}"));
    let keys = catx::foreign_keys(m, &astronauts).await;
    let rocket = match class {
        0 => plain::rocket(m.db()).await,
        1 => with_prefix::rocket(m.db()).await,
        _ => with_suffix::rocket(m.db()).await,
    }
    .unwrap_or_else(|e| panic!("Rocket.first: {e}"));
    Changed { keys, rocket }
}

/// `connection.foreign_keys(Astronaut.table_name)` as the columns of the keys left.
fn columns(changed: &Changed) -> Vec<String> {
    changed.keys.iter().map(|k| k.column.clone()).collect()
}

/// `error.message`, empty when nothing was raised.
fn message<T>(r: &loco_orm::Result<T>) -> String {
    r.as_ref()
        .err()
        .map(ToString::to_string)
        .unwrap_or_default()
}

/// `foreign_keys.map { |fk| [fk.from_table, fk.to_table, fk.column] }`.
async fn triples(m: &mut Mig, table: &str) -> Vec<(String, String, String)> {
    let mut fks = catx::foreign_keys(m, table).await;
    fks.sort_by(|a, b| a.column.cmp(&b.column));
    fks.into_iter()
        .map(|f| (f.from_table, f.to_table, f.column))
        .collect()
}

/// The test schema's `fk_test_has_pk` and `fk_test_has_fk`
/// (`test/schema/schema.rb`): `fk_id` references `pk_id` with the name `fk_name`.
async fn fk_test_setup() -> Mig {
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table("fk_test_has_pk", |t| {
            t.bigint("pk_id");
            t.primary_key("pk_id");
        });
        s.create_table("fk_test_has_fk", |t| {
            t.id();
            t.bigint("fk_id");
            t.foreign_key("fk_test_has_pk")
                .column("fk_id")
                .primary_key("pk_id")
                .name("fk_name");
        });
    })
    .await
    .unwrap_or_else(|e| panic!("setup: {e}"));
    m
}

/// The assertions shared by the two `test_foreign_keys` rows; `lines` are
/// the source lines of the size, from-table, to-table, column, primary-key and
/// name assertions.
async fn check_fk_test(m: &Mig, lines: [&str; 6]) {
    let fks: Vec<DbForeignKey> = m
        .db()
        .schema()
        .foreign_keys("fk_test_has_fk")
        .await
        .unwrap_or_else(|e| panic!("foreign_keys: {e}"));
    check(lines[0], &fks.len());
    let fk = fks.first();
    check(lines[1], &fk.map(|f| f.from_table.clone()));
    check(lines[2], &fk.map(|f| f.to_table.clone()));
    check(lines[3], &fk.map(|f| f.column().to_owned()));
    // One column, as Rails' `primary_key` is a string for such a key.
    check(lines[4], &fk.map(|f| f.primary_keys.join(", ")));
    // The key's name is not asserted on SQLite, which does not report it.
    if matches!(m.dialect(), Dialect::Postgres) {
        check(lines[5], &fk.and_then(|f| f.name.clone()));
    }
}

#[tokio::test]
async fn migration__foreign_key__test_foreign_keys() {
    let m = fk_test_setup().await;
    check_fk_test(&m, ["L12", "L15", "L16", "L17", "L18", "L19"]).await;
}

#[tokio::test]
async fn migration__foreign_key__test_foreign_keys_2() {
    let m = fk_test_setup().await;
    check_fk_test(&m, ["L199", "L202", "L203", "L204", "L205", "L206"]).await;
}

#[tokio::test]
async fn migration__foreign_key__test_change_column_of_parent_table() {
    let mut m = Mig::new().await;
    for class in 0..CHANGE_CLASSES.len() {
        let after = changed(&mut m, class, |s| {
            s.change_column_null("rockets", "name", false);
        })
        .await;
        check("L72", &after.keys.len());
        check("L75", &after.rocket);
        let fk = after.keys.first();
        check("L76", &fk.map(|f| f.from_table.clone()));
        check("L77", &fk.map(|f| f.to_table.clone()));
    }
}

#[tokio::test]
async fn migration__foreign_key__test_rename_column_of_child_table() {
    let mut m = Mig::new().await;
    for class in 0..CHANGE_CLASSES.len() {
        let after = changed(&mut m, class, |s| {
            s.rename_column("astronauts", "name", "astronaut_name");
        })
        .await;
        check("L87", &after.keys.len());
        check("L90", &after.rocket);
        let fk = after.keys.first();
        check("L91", &fk.map(|f| f.from_table.clone()));
        check("L92", &fk.map(|f| f.to_table.clone()));
    }
}

#[tokio::test]
async fn migration__foreign_key__test_rename_reference_column_of_child_table() {
    let mut m = Mig::new().await;
    for class in 0..CHANGE_CLASSES.len() {
        let after = changed(&mut m, class, |s| {
            s.rename_column("astronauts", "rocket_id", "new_rocket_id");
        })
        .await;
        check("L106", &after.keys.len());
        check("L109", &after.rocket);
        let fk = after.keys.first();
        check("L110", &fk.map(|f| f.from_table.clone()));
        check("L111", &fk.map(|f| f.to_table.clone()));
        check("L112", &fk.map(|f| f.column.clone()));
    }
}

#[tokio::test]
async fn migration__foreign_key__test_remove_reference_column_of_child_table() {
    let mut m = Mig::new().await;
    for class in 0..CHANGE_CLASSES.len() {
        let after = changed(&mut m, class, |s| {
            s.remove_column("astronauts", "rocket_id");
        })
        .await;
        check("L121", &columns(&after));
    }
}

#[tokio::test]
async fn migration__foreign_key__test_remove_foreign_key_by_column() {
    let mut m = Mig::new().await;
    for class in 0..CHANGE_CLASSES.len() {
        let after = changed(&mut m, class, |s| {
            s.remove_foreign_key_on("astronauts", "rocket_id");
        })
        .await;
        check("L130", &columns(&after));
    }
}

#[tokio::test]
async fn migration__foreign_key__test_add_foreign_key_inferes_column() {
    let mut m = setup().await;
    m.apply(|s| {
        s.add_foreign_key("astronauts", "rockets");
    })
    .await
    .unwrap_or_else(|e| panic!("add_foreign_key: {e}"));
    let fks = catx::foreign_keys(&mut m, "astronauts").await;
    check("L213", &fks.len());
    let fk = fks.first();
    check("L216", &fk.map(|f| f.from_table.clone()));
    check("L217", &fk.map(|f| f.to_table.clone()));
    check("L218", &fk.map(|f| f.column.clone()));
    check("L219", &fk.map(|f| f.primary_key.clone()));
    if m.dialect() == Dialect::Postgres {
        check("L220", &fk.map(|f| f.name.clone()));
    }
}

#[tokio::test]
async fn migration__foreign_key__test_add_foreign_key_with_column() {
    let mut m = setup().await;
    m.apply(|s| {
        s.add_foreign_key("astronauts", "rockets")
            .column("rocket_id");
    })
    .await
    .unwrap_or_else(|e| panic!("add_foreign_key: {e}"));
    let fks = catx::foreign_keys(&mut m, "astronauts").await;
    check("L227", &fks.len());
    let fk = fks.first();
    check("L230", &fk.map(|f| f.from_table.clone()));
    check("L231", &fk.map(|f| f.to_table.clone()));
    check("L232", &fk.map(|f| f.column.clone()));
    check("L233", &fk.map(|f| f.primary_key.clone()));
    if m.dialect() == Dialect::Postgres {
        check("L234", &fk.map(|f| f.name.clone()));
    }
}

#[tokio::test]
async fn migration__foreign_key__test_remove_foreign_key_with_multiple_keys_between_tables() {
    let mut m = setup().await;
    m.apply(|s| {
        s.add_column("astronauts", "backup_rocket_id", |c| {
            c.bigint().null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("add_column: {e}"));
    m.apply(|s| {
        s.add_foreign_key("astronauts", "rockets")
            .column("rocket_id");
        s.add_foreign_key("astronauts", "rockets")
            .column("backup_rocket_id");
    })
    .await
    .unwrap_or_else(|e| panic!("add_foreign_key: {e}"));
    // `remove_foreign_key :astronauts, :rockets` finds the key by its default
    // column, `rocket_id`.
    m.apply(|s| {
        s.remove_foreign_key("astronauts", "rockets");
    })
    .await
    .unwrap_or_else(|e| panic!("remove_foreign_key: {e}"));
    let fks = triples(&mut m, "astronauts").await;
    check("L272", &fks.len());
    check("L273", &fks.first().map(|f| f.2.clone()));
    m.apply(|s| {
        s.remove_foreign_key("astronauts", "rockets")
            .column("backup_rocket_id");
    })
    .await
    .unwrap_or_else(|e| panic!("remove_foreign_key: {e}"));
    check("L276", &triples(&mut m, "astronauts").await);
}

#[tokio::test]
async fn migration__foreign_key__test_add_foreign_key_with_non_standard_primary_key() {
    let mut m = setup().await;
    m.apply(|s| {
        s.create_table("space_shuttles", |t| {
            t.bigint("pk");
            t.primary_key("pk");
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create_table: {e}"));
    m.apply(|s| {
        s.add_foreign_key("astronauts", "space_shuttles")
            .column("rocket_id")
            .primary_key("pk")
            .name("custom_pk");
    })
    .await
    .unwrap_or_else(|e| panic!("add_foreign_key: {e}"));
    let fks = catx::foreign_keys(&mut m, "astronauts").await;
    check("L288", &fks.len());
    let fk = fks.first();
    check("L291", &fk.map(|f| f.from_table.clone()));
    check("L292", &fk.map(|f| f.to_table.clone()));
    check("L293", &fk.map(|f| f.primary_key.clone()));
}

/// `add_foreign_key :astronauts, :rockets, column: "rocket_id", <action>`.
async fn add_with_action(m: &mut Mig, on_delete: Option<OnDelete>, on_update: Option<OnDelete>) {
    m.apply(move |s| {
        let fk = s
            .add_foreign_key("astronauts", "rockets")
            .column("rocket_id");
        if let Some(a) = on_delete {
            fk.on_delete(a);
        }
        if let Some(a) = on_update {
            fk.on_update(a);
        }
    })
    .await
    .unwrap_or_else(|e| panic!("add_foreign_key: {e}"));
}

#[tokio::test]
async fn migration__foreign_key__test_add_on_delete_restrict_foreign_key() {
    let mut m = setup().await;
    add_with_action(&mut m, Some(OnDelete::Restrict), None).await;
    let fks = catx::foreign_keys(&mut m, "astronauts").await;
    check("L303", &fks.len());
    check(
        "L310",
        &fks.first()
            .and_then(|f| f.on_delete.as_deref())
            .map(Sym::new),
    );
}

#[tokio::test]
async fn migration__foreign_key__test_add_on_delete_cascade_foreign_key() {
    let mut m = setup().await;
    add_with_action(&mut m, Some(OnDelete::Cascade), None).await;
    let fks = catx::foreign_keys(&mut m, "astronauts").await;
    check("L318", &fks.len());
    check(
        "L321",
        &fks.first()
            .and_then(|f| f.on_delete.as_deref())
            .map(Sym::new),
    );
}

#[tokio::test]
async fn migration__foreign_key__test_add_on_delete_nullify_foreign_key() {
    let mut m = setup().await;
    add_with_action(&mut m, Some(OnDelete::SetNull), None).await;
    let fks = catx::foreign_keys(&mut m, "astronauts").await;
    check("L328", &fks.len());
    check(
        "L331",
        &fks.first()
            .and_then(|f| f.on_delete.as_deref())
            .map(Sym::new),
    );
}

#[tokio::test]
async fn migration__foreign_key__test_add_foreign_key_with_on_update() {
    let mut m = setup().await;
    add_with_action(&mut m, None, Some(OnDelete::SetNull)).await;
    let fks = catx::foreign_keys(&mut m, "astronauts").await;
    check("L348", &fks.len());
    check(
        "L351",
        &fks.first()
            .and_then(|f| f.on_update.as_deref())
            .map(Sym::new),
    );
}

#[tokio::test]
async fn migration__foreign_key__test_remove_constraint() {
    if rails_skipped() {
        return;
    }
    let mut m = setup().await;
    m.apply(|s| {
        s.add_foreign_key("astronauts", "rockets")
            .column("rocket_id")
            .name("fancy_named_fk");
    })
    .await
    .unwrap_or_else(|e| panic!("add_foreign_key: {e}"));
    check(
        "L419",
        &catx::foreign_keys(&mut m, "astronauts").await.len(),
    );
    m.apply(|s| {
        s.remove_constraint("astronauts", "fancy_named_fk");
    })
    .await
    .unwrap_or_else(|e| panic!("remove_foreign_key: {e}"));
    check("L421", &triples(&mut m, "astronauts").await);
}

#[tokio::test]
async fn migration__foreign_key__test_remove_foreign_key_by_column_2() {
    let mut m = setup().await;
    m.apply(|s| {
        s.add_foreign_key("astronauts", "rockets")
            .column("rocket_id");
    })
    .await
    .unwrap_or_else(|e| panic!("add_foreign_key: {e}"));
    check("L436", &triples(&mut m, "astronauts").await.len());
    m.apply(|s| {
        s.remove_foreign_key_on("astronauts", "rocket_id");
    })
    .await
    .unwrap_or_else(|e| panic!("remove_foreign_key: {e}"));
    check("L438", &triples(&mut m, "astronauts").await);
}

#[tokio::test]
async fn migration__foreign_key__test_remove_foreign_key_by_symbol_column() {
    let mut m = setup().await;
    m.apply(|s| {
        s.add_foreign_key("astronauts", "rockets")
            .column("rocket_id");
    })
    .await
    .unwrap_or_else(|e| panic!("add_foreign_key: {e}"));
    check("L444", &triples(&mut m, "astronauts").await.len());
    m.apply(|s| {
        s.remove_foreign_key_on("astronauts", "rocket_id");
    })
    .await
    .unwrap_or_else(|e| panic!("remove_foreign_key: {e}"));
    check("L446", &triples(&mut m, "astronauts").await);
}

#[tokio::test]
async fn migration__foreign_key__test_remove_foreign_key_by_name() {
    if rails_skipped() {
        return;
    }
    let mut m = setup().await;
    m.apply(|s| {
        s.add_foreign_key("astronauts", "rockets")
            .column("rocket_id")
            .name("fancy_named_fk");
    })
    .await
    .unwrap_or_else(|e| panic!("add_foreign_key: {e}"));
    check("L454", &triples(&mut m, "astronauts").await.len());
    m.apply(|s| {
        s.remove_foreign_key_named("astronauts", "fancy_named_fk");
    })
    .await
    .unwrap_or_else(|e| panic!("remove_foreign_key: {e}"));
    check("L456", &triples(&mut m, "astronauts").await);
}

#[tokio::test]
async fn migration__foreign_key__test_remove_foreign_key_by_the_select_one_on_the_same_table() {
    let mut m = setup().await;
    m.apply(|s| {
        s.add_foreign_key("astronauts", "rockets");
    })
    .await
    .unwrap_or_else(|e| panic!("add_foreign_key: {e}"));
    m.apply(|s| {
        s.add_reference("astronauts", "myrocket_id", "rockets")
            .foreign_key(true)
            .null();
    })
    .await
    .unwrap_or_else(|e| panic!("add_reference: {e}"));
    check("L479", &triples(&mut m, "astronauts").await.len());
    m.apply(|s| {
        s.remove_foreign_key("astronauts", "rockets")
            .column("myrocket_id");
    })
    .await
    .unwrap_or_else(|e| panic!("remove_foreign_key: {e}"));
    check("L483", &triples(&mut m, "astronauts").await);
}

#[tokio::test]
async fn migration__foreign_key__test_remove_foreign_key_with_restrict_action() {
    let mut m = setup().await;
    m.apply(|s| {
        s.add_foreign_key("astronauts", "rockets")
            .on_delete(OnDelete::Restrict);
    })
    .await
    .unwrap_or_else(|e| panic!("add_foreign_key: {e}"));
    check("L489", &triples(&mut m, "astronauts").await.len());
    m.apply(|s| {
        s.remove_foreign_key("astronauts", "rockets")
            .on_delete(OnDelete::Restrict);
    })
    .await
    .unwrap_or_else(|e| panic!("remove_foreign_key: {e}"));
    check("L491", &triples(&mut m, "astronauts").await);
}

#[tokio::test]
async fn migration__foreign_key__test_not_deferrable_foreign_key() {
    let mut m = setup().await;
    add_with_action(&mut m, None, None).await;
    let fks = catx::foreign_keys(&mut m, "astronauts").await;
    check("L595", &fks.len());
    // `fk.deferrable` is `false`, not nil.
    check(
        "L598",
        &fks.first().map(|f| {
            f.deferrable
                .as_deref()
                .map_or(Value::Bool(false), |d| Sym::new(d).ser())
        }),
    );
}

#[tokio::test]
async fn migration__foreign_key__test_deferrable_initially_deferred_foreign_key() {
    let mut m = setup().await;
    m.apply(|s| {
        s.add_foreign_key("astronauts", "rockets")
            .column("rocket_id")
            .deferrable();
    })
    .await
    .unwrap_or_else(|e| panic!("add_foreign_key: {e}"));
    let fks = catx::foreign_keys(&mut m, "astronauts").await;
    check("L605", &fks.len());
    check(
        "L608",
        &fks.first()
            .and_then(|f| f.deferrable.as_deref())
            .map(Sym::new),
    );
}

#[tokio::test]
async fn migration__foreign_key__test_add_foreign_key_is_reversible() {
    let mut m = Mig::new().await;
    // `CreateCitiesAndHousesMigration#change`, then `migrate(:down)`.
    m.apply(|s| {
        s.create_table("cities", |t| {
            t.id();
        });
        s.create_table("houses", |t| {
            t.id();
            t.bigint("city_id").null().index();
        });
        s.add_foreign_key("houses", "cities").column("city_id");
        s.remove_foreign_key("houses", "cities");
        s.add_foreign_key("houses", "cities")
            .column("city_id")
            .on_delete(OnDelete::Cascade);
    })
    .await
    .unwrap_or_else(|e| panic!("migrate up: {e}"));
    check("L757", &catx::foreign_keys(&mut m, "houses").await.len());
    m.revert_last()
        .await
        .unwrap_or_else(|e| panic!("migrate down: {e}"));
}

/// `column_for(:astronauts, :rocket_id).bigint?`.
async fn bigint(m: &mut Mig) -> bool {
    m.catalog()
        .column("astronauts", "rocket_id")
        .await
        .is_some_and(|c| c.sql_type.eq_ignore_ascii_case("bigint"))
}

#[tokio::test]
async fn migration__foreign_key__test_add_foreign_key_preserves_existing_column_types() {
    let mut m = setup().await;
    // `column_for(:astronauts, :rocket_id).bigint?` before and after the call.
    let before = bigint(&mut m).await;
    m.apply(|s| {
        s.add_foreign_key("astronauts", "rockets");
    })
    .await
    .unwrap_or_else(|e| panic!("add_foreign_key: {e}"));
    let after = bigint(&mut m).await;
    // `assert_no_changes .., from: true` holds when the value is the same `true` both times.
    check("L905", &json!({ "from": before && before == after }));
}

#[tokio::test]
async fn migration__foreign_key__test_add_foreign_key_with_non_existent_from_table_raises() {
    let mut m = setup().await;
    let r = m
        .apply(|s| {
            s.add_foreign_key("missions", "rockets");
        })
        .await;
    check_err("L355", &r);
    check_match("L358", &message(&r), "missions");
}

#[tokio::test]
async fn migration__foreign_key__test_add_foreign_key_with_non_existent_to_table_raises() {
    // The Rails test repeats the from-table case (`add_foreign_key :missions, :rockets`).
    let mut m = setup().await;
    let r = m
        .apply(|s| {
            s.add_foreign_key("missions", "rockets");
        })
        .await;
    check_err("L362", &r);
    check_match("L365", &message(&r), "missions");
}

#[tokio::test]
async fn migration__foreign_key__test_remove_foreign_key_by_column_in_change_table() {
    let mut m = Mig::new().await;
    for class in 0..CHANGE_CLASSES.len() {
        let after = changed(&mut m, class, |s| {
            s.change_table("astronauts", |t| {
                t.remove_foreign_key_on("rocket_id");
            });
        })
        .await;
        check("L141", &columns(&after));
    }
}

#[tokio::test]
async fn migration__foreign_key__test_remove_foreign_key_inferes_column() {
    let mut m = setup().await;
    m.apply(|s| {
        s.add_foreign_key("astronauts", "rockets");
    })
    .await
    .unwrap_or_else(|e| panic!("add_foreign_key: {e}"));
    check("L428", &triples(&mut m, "astronauts").await.len());
    m.apply(|s| {
        s.remove_foreign_key("astronauts", "rockets");
    })
    .await
    .unwrap_or_else(|e| panic!("remove_foreign_key: {e}"));
    check("L430", &triples(&mut m, "astronauts").await);
}

#[tokio::test]
async fn migration__foreign_key__test_remove_foreign_non_existing_foreign_key_raises() {
    let mut m = setup().await;
    let r = m
        .apply(|s| {
            s.remove_foreign_key("astronauts", "rockets");
        })
        .await;
    check_err("L469", &r);
    check("L472", &mig::call_message(&r));
}

/// `add_foreign_key :astronauts, :rockets, column: "rocket_id", deferrable: :immediate`,
/// then `[foreign_keys.size, foreign_keys.first.deferrable]`.
async fn deferrable_immediate(m: &mut Mig) -> (usize, Option<Sym>) {
    m.apply(|s| {
        s.add_foreign_key("astronauts", "rockets")
            .column("rocket_id")
            .deferrable_immediate();
    })
    .await
    .unwrap_or_else(|e| panic!("add_foreign_key: {e}"));
    let fks = catx::foreign_keys(m, "astronauts").await;
    let deferrable = fks
        .first()
        .and_then(|f| f.deferrable.as_deref().map(Sym::new));
    (fks.len(), deferrable)
}

#[tokio::test]
async fn migration__foreign_key__test_deferrable_foreign_key() {
    let mut m = setup().await;
    let seen = Arc::new(Mutex::new(Vec::new()));
    let log = seen.clone();
    m.db().on_statement(move |e| {
        log.lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(e.sql().to_owned());
    });
    let (size, deferrable) = deferrable_immediate(&mut m).await;
    let sql = seen
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .join("\n");
    check_match(
        "L580",
        &sql,
        r#"\("id"\)\s+DEFERRABLE INITIALLY IMMEDIATE\W*$"#,
    );
    check("L585", &size);
    check("L588", &deferrable);
}

#[tokio::test]
async fn migration__foreign_key__test_deferrable_initially_immediate_foreign_key() {
    let mut m = setup().await;
    let (size, deferrable) = deferrable_immediate(&mut m).await;
    check("L615", &size);
    check("L618", &deferrable);
}

#[tokio::test]
async fn migration__foreign_key__test_remove_foreign_key_with_if_exists_not_set() {
    let mut m = setup().await;
    m.apply(|s| {
        s.add_foreign_key("astronauts", "rockets");
    })
    .await
    .unwrap_or_else(|e| panic!("add_foreign_key: {e}"));
    check("L843", &triples(&mut m, "astronauts").await.len());
    m.apply(|s| {
        s.remove_foreign_key("astronauts", "rockets");
    })
    .await
    .unwrap_or_else(|e| panic!("remove_foreign_key: {e}"));
    check("L846", &triples(&mut m, "astronauts").await);
    let r = m
        .apply(|s| {
            s.remove_foreign_key("astronauts", "rockets");
        })
        .await;
    check_err("L848", &r);
    check("L852", &mig::call_message(&r));
}

#[tokio::test]
async fn migration__foreign_key__test_add_foreign_key_with_if_not_exists_not_set() {
    let mut m = setup().await;
    m.apply(|s| {
        s.add_foreign_key("astronauts", "rockets");
    })
    .await
    .unwrap_or_else(|e| panic!("add_foreign_key: {e}"));
    check("L869", &triples(&mut m, "astronauts").await.len());
    let r = m
        .apply(|s| {
            s.add_foreign_key("astronauts", "rockets");
        })
        .await;
    // `if current_adapter?(:SQLite3Adapter)`: nothing raised, and there are two keys;
    // else the database's duplicate-constraint error.
    match Dialect::current() {
        Dialect::Sqlite => {
            let twice = r.is_ok() && triples(&mut m, "astronauts").await.len() == 2;
            check(
                "L872",
                &mig::returned(twice, mig::altered(m.dialect(), "astronauts")),
            );
        }
        Dialect::Postgres => {
            check_err("L876", &r);
            check_match(
                "L889",
                &message(&r),
                r#"for relation "astronauts" already exists"#,
            );
        }
    }
}

/// `CompositeForeignKeyTest`'s setup: `rockets` keyed by `(tenant_id, id)`.
async fn setup_composite() -> Mig {
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table("rockets", |t| {
            t.integer("tenant_id");
            t.integer("id");
            t.primary_key(["tenant_id", "id"]);
        });
        s.create_table("astronauts", |t| {
            t.id();
            t.integer("rocket_id").null();
            t.integer("rocket_tenant_id").null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("setup: {e}"));
    m
}

#[tokio::test]
async fn migration__foreign_key__test_add_composite_foreign_key_raises_without_options() {
    let mut m = setup_composite().await;
    let r = m
        .apply(|s| {
            s.add_foreign_key("astronauts", "rockets");
        })
        .await;
    check_err("L937", &r);
    match m.dialect() {
        Dialect::Postgres => check_match(
            "L942",
            &message(&r),
            r#"there is no unique constraint matching given keys for referenced table "rockets""#,
        ),
        Dialect::Sqlite => check_match(
            "L944",
            &message(&r),
            r#"foreign key mismatch - "astronauts" referencing "rockets""#,
        ),
    }
}

#[tokio::test]
async fn migration__foreign_key__test_add_composite_foreign_key_infers_column() {
    let mut m = setup_composite().await;
    m.apply(|s| {
        s.add_foreign_key("astronauts", "rockets")
            .primary_key(["tenant_id", "id"]);
    })
    .await
    .unwrap_or_else(|e| panic!("add_foreign_key: {e}"));
    let fks = catx::foreign_key_columns(&mut m, "astronauts").await;
    check("L959", &fks.len());
    check("L962", &fks.first());
}

#[tokio::test]
async fn migration__foreign_key__test_add_composite_foreign_key_raises_if_column_and_primary_key_sizes_mismatch(
) {
    let mut m = setup_composite().await;
    let r = m
        .apply(|s| {
            s.add_foreign_key("astronauts", "rockets")
                .column("rocket_id")
                .primary_key(["tenant_id", "id"]);
        })
        .await;
    check_err("L966", &r);
    check_held(
        "L966/2:assert",
        &["assert"],
        message(&r).contains(":column must reference all the :primary_key columns"),
    );
}

#[tokio::test]
async fn migration__foreign_key__test_remove_foreign_key() {
    let mut m = setup_composite().await;
    m.apply(|s| {
        s.add_foreign_key("astronauts", "rockets")
            .primary_key(["tenant_id", "id"]);
    })
    .await
    .unwrap_or_else(|e| panic!("add_foreign_key: {e}"));
    check(
        "L991",
        &catx::foreign_key_columns(&mut m, "astronauts").await.len(),
    );
    m.apply(|s| {
        s.remove_foreign_key("astronauts", "rockets");
    })
    .await
    .unwrap_or_else(|e| panic!("remove_foreign_key: {e}"));
    check(
        "L994",
        &catx::foreign_key_columns(&mut m, "astronauts").await,
    );
}

// ---- schema dumping (`dump_table_schema "astronauts"`) ---------------------------------

async fn dump_astronauts(m: &Mig) -> String {
    m.db()
        .dump_schema(&loco_orm::migrate::DumpOptions::new().only(&["astronauts"]))
        .await
        .unwrap_or_else(|e| panic!("dump: {e}"))
        .render()
}

const AFK: &str = r#"s\.add_foreign_key\("astronauts", "rockets"\)\.column\("rocket_id"\)"#;

#[tokio::test]
async fn migration__foreign_key__test_schema_dumping_with_validate_false() {
    if rails_skipped() {
        return;
    }
    let mut m = setup().await;
    m.apply(|s| {
        s.add_foreign_key("astronauts", "rockets")
            .column("rocket_id")
            .validate(false);
    })
    .await
    .unwrap_or_else(|e| panic!("add_foreign_key: {e}"));
    let out = dump_astronauts(&m).await;
    check_match("L555", &out, &format!(r"{AFK}\.validate\(false\);$"));
}

#[tokio::test]
async fn migration__foreign_key__test_schema_dumping_with_validate_true() {
    if rails_skipped() {
        return;
    }
    let mut m = setup().await;
    m.apply(|s| {
        s.add_foreign_key("astronauts", "rockets")
            .column("rocket_id")
            .validate(true);
    })
    .await
    .unwrap_or_else(|e| panic!("add_foreign_key: {e}"));
    let out = dump_astronauts(&m).await;
    check_match("L563", &out, &format!(r"{AFK};$"));
}

async fn dump_with_fk(
    f: impl Fn(&mut loco_orm::migrate::Schema) + Send + Sync + 'static,
) -> (Mig, String) {
    let mut m = setup().await;
    m.apply(f)
        .await
        .unwrap_or_else(|e| panic!("add_foreign_key: {e}"));
    let out = dump_astronauts(&m).await;
    (m, out)
}

#[tokio::test]
async fn migration__foreign_key__test_schema_dumping_with_defferable() {
    let (_m, out) = dump_with_fk(|s| {
        s.add_foreign_key("astronauts", "rockets")
            .column("rocket_id")
            .deferrable_immediate();
    })
    .await;
    check_match("L626", &out, &format!(r"{AFK}\.deferrable_immediate\(\);$"));
}

#[tokio::test]
async fn migration__foreign_key__test_schema_dumping_with_disabled_defferable() {
    // `deferrable: false` is the default: nothing is added to the key.
    let (_m, out) = dump_with_fk(|s| {
        s.add_foreign_key("astronauts", "rockets")
            .column("rocket_id");
    })
    .await;
    check_match("L634", &out, &format!(r"{AFK};$"));
}

#[tokio::test]
async fn migration__foreign_key__test_schema_dumping_with_defferable_initially_deferred() {
    let (_m, out) = dump_with_fk(|s| {
        s.add_foreign_key("astronauts", "rockets")
            .column("rocket_id")
            .deferrable();
    })
    .await;
    check_match("L642", &out, &format!(r"{AFK}\.deferrable\(\);$"));
}

#[tokio::test]
async fn migration__foreign_key__test_schema_dumping_with_defferable_initially_immediate() {
    let (_m, out) = dump_with_fk(|s| {
        s.add_foreign_key("astronauts", "rockets")
            .column("rocket_id")
            .deferrable_immediate();
    })
    .await;
    check_match("L650", &out, &format!(r"{AFK}\.deferrable_immediate\(\);$"));
}

#[tokio::test]
async fn migration__foreign_key__test_schema_dumping_with_special_chars_deferrable() {
    let (_m, out) = dump_with_fk(|s| {
        s.add_reference("astronauts", "røcket_id", "rockets")
            .null()
            .foreign_key(true)
            .deferrable();
    })
    .await;
    check_match(
        "L658",
        &out,
        r#"s\.add_foreign_key\("astronauts", "rockets"\)\.column\("røcket_id"\)\.deferrable\(\);$"#,
    );
}

#[tokio::test]
async fn migration__foreign_key__test_schema_dumping() {
    // L706 (`add_foreign_key :astronauts, :rockets`) and the composite key at L1002 share
    // this name; the oracle serves the one on this line.
    let (_m, out) = dump_with_fk(|s| {
        s.add_foreign_key("astronauts", "rockets");
    })
    .await;
    check_match("L706", &out, &format!(r"{AFK};$"));
}

#[tokio::test]
async fn migration__foreign_key__test_schema_dumping_with_options() {
    let cx = Cx::new(&[]).await;
    let dump = cx
        .db()
        .dump_schema(&loco_orm::migrate::DumpOptions::new().only(&["fk_test_has_fk"]))
        .await
        .unwrap_or_else(|e| panic!("dump: {e}"))
        .render();
    let plain = r#"s\.add_foreign_key\("fk_test_has_fk", "fk_test_has_pk"\)\.column\("fk_id"\)\.primary_key\("pk_id"\)"#;
    if cx.dialect() == Dialect::Sqlite {
        // SQLite reports no constraint names to Rails; loco-orm reads the one the
        // `CREATE TABLE` text gives, so the dump has the name here as well.
        check_match("L712", &dump, &format!(r#"{plain}\.name\("fk_name"\);$"#));
    } else {
        check_match("L714", &dump, &format!(r#"{plain}\.name\("fk_name"\);$"#));
    }
}

#[tokio::test]
async fn migration__foreign_key__test_schema_dumping_with_custom_fk_ignore_pattern() {
    let mut m = setup().await;
    m.apply(|s| {
        s.add_foreign_key("astronauts", "rockets")
            .column("rocket_id")
            .name("ignored_fk_astronauts_rockets");
    })
    .await
    .unwrap_or_else(|e| panic!("add_foreign_key: {e}"));
    let out = m
        .db()
        .dump_schema(
            &loco_orm::migrate::DumpOptions::new()
                .only(&["astronauts"])
                .fk_ignore_where(|name| name.starts_with("ignored_")),
        )
        .await
        .unwrap_or_else(|e| panic!("dump: {e}"))
        .render();
    check_match("L724", &out, &format!(r"{AFK};$"));
}

#[tokio::test]
async fn migration__foreign_key__test_schema_dumping_on_delete_and_on_update_options() {
    let (_m, out) = dump_with_fk(|s| {
        s.add_foreign_key("astronauts", "rockets")
            .column("rocket_id")
            .on_delete(OnDelete::SetNull)
            .on_update(OnDelete::Cascade);
    })
    .await;
    check_match(
        "L733",
        &out,
        &format!(r"{AFK}\.on_delete\(OnDelete::SetNull\)\.on_update\(OnDelete::Cascade\);$"),
    );
}

#[tokio::test]
async fn migration__foreign_key__test_foreign_key_constraint_is_not_cached_incorrectly() {
    let mut m = Mig::new().await;
    // `CreateCitiesAndHousesMigration`: add, remove, and add again with a cascade.
    m.apply(|s| {
        s.create_table("cities", |t| {
            t.id();
        });
        s.create_table("houses", |t| {
            t.id();
            t.bigint("city_id").null().index();
        });
        s.add_foreign_key("houses", "cities").column("city_id");
        s.remove_foreign_key("houses", "cities");
        s.add_foreign_key("houses", "cities")
            .column("city_id")
            .on_delete(OnDelete::Cascade);
    })
    .await
    .unwrap_or_else(|e| panic!("migrate: {e}"));
    let out = m
        .db()
        .dump_schema(&loco_orm::migrate::DumpOptions::new().only(&["houses"]))
        .await
        .unwrap_or_else(|e| panic!("dump: {e}"))
        .render();
    check_match(
        "L771",
        &out,
        r#"s\.add_foreign_key\("houses", "cities"\)\.column\("city_id"\)\.on_delete\(OnDelete::Cascade\);$"#,
    );
}

#[tokio::test]
async fn migration__foreign_key__test_schema_dumping_2() {
    let mut m = setup_composite().await;
    m.apply(|s| {
        s.add_foreign_key("astronauts", "rockets")
            .primary_key(["tenant_id", "id"]);
    })
    .await
    .unwrap_or_else(|e| panic!("add_foreign_key: {e}"));
    let out = dump_astronauts(&m).await;
    check_match(
        "L1002",
        &out,
        r#"s\.add_foreign_key\("astronauts", "rockets"\)\.column\(\["rocket_tenant_id", "rocket_id"\]\)\.primary_key\(\["tenant_id", "id"\]\);$"#,
    );
}

// ---- `foreign_key_exists?` (D120): `db.schema().foreign_keys(..)` ---------------------

use loco_orm_conformance::ar::assoc::s2::{foreign_key_exists, FkWant};

#[tokio::test]
async fn migration__foreign_key__test_foreign_key_to_table_in_quoted_schema() {
    if rails_skipped() {
        return;
    }
    let mut m = setup().await;
    for sql in [
        r#"DROP SCHEMA IF EXISTS "Aerospace" CASCADE"#,
        r#"CREATE SCHEMA "Aerospace""#,
        r#"CREATE TABLE "Aerospace".boosters (id serial primary key)"#,
    ] {
        m.execute(sql)
            .await
            .unwrap_or_else(|e| panic!("{sql}: {e}"));
    }
    m.apply(|s| {
        s.add_column("astronauts", "booster_id", |c| {
            c.integer().null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("add_column: {e}"));
    m.execute(
        "ALTER TABLE astronauts ADD CONSTRAINT fk_booster FOREIGN KEY (booster_id) \
         REFERENCES \"Aerospace\".boosters(id)",
    )
    .await
    .unwrap_or_else(|e| panic!("add constraint: {e}"));
    let keys = m
        .db()
        .schema()
        .foreign_keys("astronauts")
        .await
        .unwrap_or_else(|e| panic!("foreign_keys: {e}"));
    let fk = keys
        .iter()
        .find(|k| k.name.as_deref() == Some("fk_booster"));
    check_passes("L674", fk.is_some());
    check("L675", &fk.map(|k| k.to_table.clone()));
    m.execute(r#"DROP SCHEMA IF EXISTS "Aerospace" CASCADE"#)
        .await
        .unwrap_or_else(|e| panic!("drop schema: {e}"));
}

#[tokio::test]
async fn migration__foreign_key__test_foreign_key_exists() {
    let mut m = setup().await;
    m.apply(|s| {
        s.add_foreign_key("astronauts", "rockets");
    })
    .await
    .unwrap_or_else(|e| panic!("add_foreign_key: {e}"));
    let to = |t| FkWant {
        to_table: Some(t),
        ..FkWant::default()
    };
    check(
        "L371",
        &foreign_key_exists(m.db(), "astronauts", &to("rockets")).await,
    );
    check(
        "L372",
        &foreign_key_exists(m.db(), "astronauts", &to("stars")).await,
    );
}

#[tokio::test]
async fn migration__foreign_key__test_foreign_key_exists_referencing_table_having_keyword_as_name()
{
    let mut m = setup().await;
    m.apply(|s| {
        s.create_table("user", |t| {
            t.id();
        });
        s.add_column("rockets", "user_id", |c| {
            c.bigint().null();
        });
        s.add_foreign_key("rockets", "user");
    })
    .await
    .unwrap_or_else(|e| panic!("add_foreign_key: {e}"));
    let want = FkWant {
        to_table: Some("user"),
        ..FkWant::default()
    };
    check("L379", &foreign_key_exists(m.db(), "rockets", &want).await);
}

#[tokio::test]
async fn migration__foreign_key__test_foreign_key_exists_by_column() {
    let mut m = setup().await;
    m.apply(|s| {
        s.add_foreign_key("astronauts", "rockets")
            .column("rocket_id");
    })
    .await
    .unwrap_or_else(|e| panic!("add_foreign_key: {e}"));
    let col = |c: &'static [&'static str]| FkWant {
        column: Some(c),
        ..FkWant::default()
    };
    check(
        "L388",
        &foreign_key_exists(m.db(), "astronauts", &col(&["rocket_id"])).await,
    );
    check(
        "L389",
        &foreign_key_exists(m.db(), "astronauts", &col(&["star_id"])).await,
    );
}

#[tokio::test]
async fn migration__foreign_key__test_foreign_key_exists_by_name() {
    if rails_skipped() {
        return;
    }
    let mut m = setup().await;
    m.apply(|s| {
        s.add_foreign_key("astronauts", "rockets")
            .column("rocket_id")
            .name("fancy_named_fk");
    })
    .await
    .unwrap_or_else(|e| panic!("add_foreign_key: {e}"));
    let name = |n| FkWant {
        name: Some(n),
        ..FkWant::default()
    };
    check(
        "L397",
        &foreign_key_exists(m.db(), "astronauts", &name("fancy_named_fk")).await,
    );
    check(
        "L398",
        &foreign_key_exists(m.db(), "astronauts", &name("other_fancy_named_fk")).await,
    );
}

#[tokio::test]
async fn migration__foreign_key__test_foreign_key_exists_in_change_table() {
    let mut m = setup().await;
    let answers = Arc::new(Mutex::new(Vec::new()));
    let log = answers.clone();
    m.apply(move |s| {
        s.change_table("astronauts", |t| {
            t.foreign_key("rockets")
                .column("rocket_id")
                .name("fancy_named_fk");
            // The body is recorded more than once: the last answers count.
            *log.lock().unwrap_or_else(PoisonError::into_inner) = vec![
                t.foreign_key_exists_on("rocket_id"),
                t.foreign_key_exists_on("star_id"),
                t.foreign_key_name_exists("fancy_named_fk"),
                t.foreign_key_name_exists("other_fancy_named_fk"),
            ];
        });
    })
    .await
    .unwrap_or_else(|e| panic!("change_table: {e}"));
    let answers = answers
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone();
    check("L405", &answers.first());
    check("L406", &answers.get(1));
    if m.dialect() == Dialect::Postgres {
        check("L409", &answers.get(2));
        check("L410", &answers.get(3));
    }
}

#[tokio::test]
async fn migration__foreign_key__test_foreign_key_exists_2() {
    let mut m = setup_composite().await;
    m.apply(|s| {
        s.add_foreign_key("astronauts", "rockets")
            .primary_key(["tenant_id", "id"]);
    })
    .await
    .unwrap_or_else(|e| panic!("add_foreign_key: {e}"));
    let to = |t| FkWant {
        to_table: Some(t),
        ..FkWant::default()
    };
    check(
        "L974",
        &foreign_key_exists(m.db(), "astronauts", &to("rockets")).await,
    );
    check(
        "L975",
        &foreign_key_exists(m.db(), "astronauts", &to("stars")).await,
    );
}

#[tokio::test]
async fn migration__foreign_key__test_foreign_key_exists_by_options() {
    let mut m = setup_composite().await;
    m.apply(|s| {
        s.add_foreign_key("astronauts", "rockets")
            .primary_key(["tenant_id", "id"]);
    })
    .await
    .unwrap_or_else(|e| panic!("add_foreign_key: {e}"));
    let db = m.db();
    let q = |column, primary_key| FkWant {
        to_table: Some("rockets"),
        column,
        primary_key,
        name: None,
    };
    check(
        "L981",
        &foreign_key_exists(db, "astronauts", &q(None, Some(&["tenant_id", "id"]))).await,
    );
    check(
        "L982",
        &foreign_key_exists(
            db,
            "astronauts",
            &q(
                Some(&["rocket_tenant_id", "rocket_id"]),
                Some(&["tenant_id", "id"]),
            ),
        )
        .await,
    );
    check(
        "L984",
        &foreign_key_exists(db, "astronauts", &q(None, Some(&["id", "tenant_id"]))).await,
    );
    check(
        "L985",
        &foreign_key_exists(db, "astronauts", &q(None, Some(&["id"]))).await,
    );
    check(
        "L986",
        &foreign_key_exists(db, "astronauts", &q(Some(&["rocket_id"]), None)).await,
    );
}

// ---- `if_exists` / `if_not_exists` (D229) ------------------------------------------------

#[tokio::test]
async fn migration__foreign_key__test_add_foreign_key_with_if_not_exists_to_already_referenced_table(
) {
    let mut m = setup().await;
    m.apply(|s| {
        s.add_foreign_key("astronauts", "rockets")
            .column("favorite_rocket_id");
    })
    .await
    .unwrap_or_else(|e| panic!("add_foreign_key: {e}"));
    m.apply(|s| {
        s.add_foreign_key("astronauts", "rockets").if_not_exists();
    })
    .await
    .unwrap_or_else(|e| panic!("add_foreign_key if_not_exists: {e}"));
    let fks = triples(&mut m, "astronauts").await;
    check("L242", &fks.len());
    check("L243", &fks.iter().all(|f| f.1 == "rockets"));
    // `triples` is sorted by column.
    check("L244", &fks.iter().map(|f| f.2.clone()).collect::<Vec<_>>());
}

#[tokio::test]
async fn migration__foreign_key__test_add_foreign_key_with_if_not_exists_considers_primary_key_option(
) {
    let mut m = setup().await;
    m.apply(|s| {
        s.add_column("rockets", "id_for_type_change", |c| {
            c.bigint().null();
        });
        // Is needed to be able to reference by foreign key.
        s.add_index("rockets", "id_for_type_change").unique();
    })
    .await
    .unwrap_or_else(|e| panic!("add_column: {e}"));
    m.apply(|s| {
        s.add_foreign_key("astronauts", "rockets");
    })
    .await
    .unwrap_or_else(|e| panic!("add_foreign_key: {e}"));
    // Rails infers the column `rocket_id`, whatever the single `primary_key:` is.
    m.apply(|s| {
        s.add_foreign_key("astronauts", "rockets")
            .primary_key("id_for_type_change")
            .name("custom_pk")
            .if_not_exists();
    })
    .await
    .unwrap_or_else(|e| panic!("add_foreign_key if_not_exists: {e}"));
    let fks = m.catalog().foreign_keys("astronauts").await;
    check("L258", &fks.len());
    check("L259", &fks.iter().all(|f| f.to_table == "rockets"));
    let mut keys: Vec<String> = fks.iter().map(|f| f.primary_key.clone()).collect();
    keys.sort();
    check("L260", &keys);
}

#[tokio::test]
async fn migration__foreign_key__test_remove_foreign_key_if_exists_and_custom_column() {
    let mut m = setup().await;
    m.apply(|s| {
        s.add_column("astronauts", "myrocket_id", |c| {
            c.bigint().null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("add_column: {e}"));
    m.apply(|s| {
        s.add_foreign_key("astronauts", "rockets");
    })
    .await
    .unwrap_or_else(|e| panic!("add_foreign_key: {e}"));
    check("L462", &triples(&mut m, "astronauts").await.len());
    m.apply(|s| {
        s.remove_foreign_key("astronauts", "rockets")
            .column("myrocket_id")
            .if_exists();
    })
    .await
    .unwrap_or_else(|e| panic!("remove_foreign_key if_exists: {e}"));
    check("L465", &triples(&mut m, "astronauts").await.len());
}

#[tokio::test]
async fn migration__foreign_key__test_remove_foreign_key_with_if_exists_set() {
    let mut m = setup().await;
    m.apply(|s| {
        s.add_foreign_key("astronauts", "rockets");
    })
    .await
    .unwrap_or_else(|e| panic!("add_foreign_key: {e}"));
    check("L857", &triples(&mut m, "astronauts").await.len());
    m.apply(|s| {
        s.remove_foreign_key("astronauts", "rockets").if_exists();
    })
    .await
    .unwrap_or_else(|e| panic!("remove_foreign_key if_exists: {e}"));
    check("L860", &triples(&mut m, "astronauts").await);
    m.apply(|s| {
        s.remove_foreign_key("astronauts", "rockets").if_exists();
    })
    .await
    .unwrap_or_else(|e| panic!("remove_foreign_key if_exists again: {e}"));
    let none = triples(&mut m, "astronauts").await.is_empty();
    check("L862", &mig::returned(none, serde_json::Value::Null));
}

#[tokio::test]
async fn migration__foreign_key__test_add_foreign_key_with_if_not_exists_set() {
    let mut m = setup().await;
    m.apply(|s| {
        s.add_foreign_key("astronauts", "rockets");
    })
    .await
    .unwrap_or_else(|e| panic!("add_foreign_key: {e}"));
    check("L897", &triples(&mut m, "astronauts").await.len());
    m.apply(|s| {
        s.add_foreign_key("astronauts", "rockets").if_not_exists();
    })
    .await
    .unwrap_or_else(|e| panic!("add_foreign_key if_not_exists: {e}"));
    // `assert_nothing_raised` records the statement's return: nothing on PostgreSQL, the
    // rebuilt copy's name on SQLite.
    let once = triples(&mut m, "astronauts").await.len() == 1;
    check(
        "L899",
        &mig::returned(once, mig::altered(m.dialect(), "astronauts")),
    );
}

// ---- `validate_foreign_key` / `validate_constraint` (D229) -------------------------------

/// `foreign_keys("astronauts").first`, read through `db.schema()`.
async fn first_fk(m: &Mig) -> Option<loco_orm::reflect::DbForeignKey> {
    use loco_orm::reflect::Reflect;
    m.db()
        .schema()
        .foreign_keys("astronauts")
        .await
        .unwrap_or_else(|e| panic!("foreign_keys: {e}"))
        .into_iter()
        .next()
}

#[tokio::test]
async fn migration__foreign_key__test_add_invalid_foreign_key() {
    if rails_skipped() {
        return;
    }
    let mut m = setup().await;
    m.apply(|s| {
        s.add_foreign_key("astronauts", "rockets")
            .column("rocket_id")
            .validate(false);
    })
    .await
    .unwrap_or_else(|e| panic!("add_foreign_key: {e}"));
    check("L499", &triples(&mut m, "astronauts").await.len());
    // `assert_not_predicate fk, :validated?` records that the assertion held.
    let fk = first_fk(&m).await;
    check("L502", &fk.as_ref().map(|f| !f.validated));
    check("L502/1:refute", &fk.map(|f| f.validated));
}

#[tokio::test]
async fn migration__foreign_key__test_validate_foreign_key_infers_column() {
    if rails_skipped() {
        return;
    }
    let mut m = setup().await;
    m.apply(|s| {
        s.add_foreign_key("astronauts", "rockets").validate(false);
    })
    .await
    .unwrap_or_else(|e| panic!("add_foreign_key: {e}"));
    let fk = first_fk(&m).await;
    check("L507", &fk.as_ref().map(|f| !f.validated));
    check("L507/1:refute", &fk.map(|f| f.validated));
    m.apply(|s| {
        s.validate_foreign_key("astronauts", "rockets");
    })
    .await
    .unwrap_or_else(|e| panic!("validate_foreign_key: {e}"));
    let fk = first_fk(&m).await;
    check("L510", &fk.as_ref().map(|f| f.validated));
    check("L510/1:assert", &fk.map(|f| f.validated));
}

/// `add_foreign_key :astronauts, :rockets, column: "rocket_id", validate: false`, then
/// `validate_foreign_key` with `validate`; `keys` are the lines of the `refute_predicate`
/// before and the `assert_predicate` after.
async fn validate_by(
    name: Option<&'static str>,
    validate: fn(&mut loco_orm::migrate::Schema),
    keys: [&str; 2],
) {
    let mut m = setup().await;
    m.apply(move |s| {
        let fk = s
            .add_foreign_key("astronauts", "rockets")
            .column("rocket_id")
            .validate(false);
        if let Some(name) = name {
            fk.name(name);
        }
    })
    .await
    .unwrap_or_else(|e| panic!("add_foreign_key: {e}"));
    let fk = first_fk(&m).await;
    check(keys[0], &fk.as_ref().map(|f| !f.validated));
    check(&format!("{}/1:refute", keys[0]), &fk.map(|f| f.validated));
    m.apply(validate)
        .await
        .unwrap_or_else(|e| panic!("validate_foreign_key: {e}"));
    let fk = first_fk(&m).await;
    check(keys[1], &fk.as_ref().map(|f| f.validated));
    check(&format!("{}/1:assert", keys[1]), &fk.map(|f| f.validated));
}

#[tokio::test]
async fn migration__foreign_key__test_validate_foreign_key_by_column() {
    if rails_skipped() {
        return;
    }
    validate_by(
        None,
        |s| s.validate_foreign_key_on("astronauts", "rocket_id"),
        ["L515", "L518"],
    )
    .await;
}

#[tokio::test]
async fn migration__foreign_key__test_validate_foreign_key_by_symbol_column() {
    if rails_skipped() {
        return;
    }
    // `column: :rocket_id` and `column: "rocket_id"` are one name in Rust.
    validate_by(
        None,
        |s| s.validate_foreign_key_on("astronauts", "rocket_id"),
        ["L523", "L526"],
    )
    .await;
}

#[tokio::test]
async fn migration__foreign_key__test_validate_foreign_key_by_name() {
    if rails_skipped() {
        return;
    }
    validate_by(
        Some("fancy_named_fk"),
        |s| s.validate_foreign_key_named("astronauts", "fancy_named_fk"),
        ["L531", "L534"],
    )
    .await;
}

#[tokio::test]
async fn migration__foreign_key__test_validate_foreign_non_existing_foreign_key_raises() {
    if rails_skipped() {
        return;
    }
    let mut m = setup().await;
    let r = m
        .apply(|s| {
            s.validate_foreign_key("astronauts", "rockets");
        })
        .await;
    check_err("L538", &r);
}

#[tokio::test]
async fn migration__foreign_key__test_validate_constraint_by_name() {
    if rails_skipped() {
        return;
    }
    let mut m = setup().await;
    m.apply(|s| {
        s.add_foreign_key("astronauts", "rockets")
            .column("rocket_id")
            .name("fancy_named_fk")
            .validate(false);
    })
    .await
    .unwrap_or_else(|e| panic!("add_foreign_key: {e}"));
    m.apply(|s| s.validate_constraint("astronauts", "fancy_named_fk"))
        .await
        .unwrap_or_else(|e| panic!("validate_constraint: {e}"));
    let fk = first_fk(&m).await;
    check("L547", &fk.as_ref().map(|f| f.validated));
    check("L547/1:assert", &fk.map(|f| f.validated));
}

#[tokio::test]
async fn migration__foreign_key__test_add_invalid_foreign_key_2() {
    if rails_skipped() {
        return;
    }
    // SQLite has no `NOT VALID`: `validate: false` is ignored and the key is validated.
    let mut m = setup().await;
    m.apply(|s| {
        s.add_foreign_key("astronauts", "rockets")
            .column("rocket_id")
            .validate(false);
    })
    .await
    .unwrap_or_else(|e| panic!("add_foreign_key: {e}"));
    check("L571", &triples(&mut m, "astronauts").await.len());
    let fk = first_fk(&m).await;
    check("L574", &fk.as_ref().map(|f| f.validated));
    check("L574/1:assert", &fk.map(|f| f.validated));
}

// ---- foreign keys under a table name prefix or suffix (D229) ----------------------------

/// `CreateSchoolsAndClassesMigration`: `classes.school_id` and, after it, the key.
fn schools_and_classes() -> Step {
    Step::new(|s| {
        s.create_table("schools", |t| {
            t.id();
        });
        s.create_table("classes", |t| {
            t.id();
            t.references("school_id", "schools").foreign_key(false);
        });
        s.add_foreign_key("classes", "schools");
    })
}

/// Migrate `schools_and_classes` (and `more`, version 2) up with the affixes around every
/// table, then read the keys of `table`.
async fn keys_under(names: &TableNames, more: Option<Step>, table: &str) -> (Mig, Vec<String>) {
    let mut m = Mig::new().await;
    let mut migrations = Migrations::new().table_names(names).add(
        1,
        "create_schools_and_classes",
        schools_and_classes(),
    );
    if let Some(step) = more {
        migrations = migrations.add(2, "more", step);
    }
    Migrator::new(m.db(), migrations)
        .up()
        .await
        .unwrap_or_else(|e| panic!("migrate up: {e}"));
    let keys = m
        .catalog()
        .foreign_keys(table)
        .await
        .into_iter()
        .map(|k| k.to_table)
        .collect();
    (m, keys)
}

#[tokio::test]
async fn migration__foreign_key__test_add_foreign_key_with_prefix() {
    if rails_skipped() {
        return;
    }
    let (_m, keys) = keys_under(&TableNames::new("p_", ""), None, "p_classes").await;
    check("L793", &keys.len());
}

#[tokio::test]
async fn migration__foreign_key__test_add_foreign_key_with_suffix() {
    if rails_skipped() {
        return;
    }
    let (_m, keys) = keys_under(&TableNames::new("", "_s"), None, "classes_s").await;
    check("L803", &keys.len());
}

#[tokio::test]
async fn migration__foreign_key__test_remove_foreign_key_with_prefix() {
    if rails_skipped() {
        return;
    }
    let names = TableNames::new("p_", "");
    let (mut m, keys) = keys_under(&names, None, "p_classes").await;
    check("L814", &keys.len());
    // `@connection.remove_foreign_key :p_classes` takes whichever key is first. A removal here says
    // which one it means (D6430), so the port names the table; the prefix is what is tested.
    let remove = Migrations::new()
        .table_names(&names)
        .add(1, "create_schools_and_classes", schools_and_classes())
        .add(
            2,
            "remove",
            Step::new(|s| {
                s.remove_foreign_key("classes", "schools");
            }),
        );
    Migrator::new(m.db(), remove)
        .up()
        .await
        .unwrap_or_else(|e| panic!("remove_foreign_key: {e}"));
    let left: Vec<String> = m
        .catalog()
        .foreign_keys("p_classes")
        .await
        .into_iter()
        .map(|k| k.to_table)
        .collect();
    check("L818", &left);
}

#[tokio::test]
async fn migration__foreign_key__test_remove_foreign_key_with_suffix() {
    if rails_skipped() {
        return;
    }
    let names = TableNames::new("", "_s");
    let (mut m, keys) = keys_under(&names, None, "classes_s").await;
    check("L830", &keys.len());
    // The table is named, as in the test above.
    let remove = Migrations::new()
        .table_names(&names)
        .add(1, "create_schools_and_classes", schools_and_classes())
        .add(
            2,
            "remove",
            Step::new(|s| {
                s.remove_foreign_key("classes", "schools");
            }),
        );
    Migrator::new(m.db(), remove)
        .up()
        .await
        .unwrap_or_else(|e| panic!("remove_foreign_key: {e}"));
    let left: Vec<String> = m
        .catalog()
        .foreign_keys("classes_s")
        .await
        .into_iter()
        .map(|k| k.to_table)
        .collect();
    check("L834", &left);
}

#[tokio::test]
async fn migration__foreign_key__test_does_not_create_foreign_keys_when_bypassed_by_config() {
    // SQLite only: `SQLite3Adapter.new(foreign_keys: false)`.
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let db = loco_orm::Db::connect_with(
        loco_orm::ConnectOptions::new("sqlite::memory:")
            .max_connections(1)
            .foreign_keys(false),
    )
    .await
    .unwrap_or_else(|e| panic!("connect: {e}"));
    Migrator::new(
        &db,
        Migrations::new().add(
            1,
            "rockets",
            Step::new(|s| {
                s.create_table_force("rockets", |t| {
                    t.id();
                    t.string("name").null();
                });
                s.create_table_force("astronauts", |t| {
                    t.id();
                    t.string("name").null();
                    t.references("rocket_id", "rockets");
                });
                s.add_foreign_key("astronauts", "rockets");
            }),
        ),
    )
    .up()
    .await
    .unwrap_or_else(|e| panic!("migrate: {e}"));
    let keys = db
        .schema()
        .foreign_keys("astronauts")
        .await
        .unwrap_or_else(|e| panic!("foreign_keys: {e}"));
    check("L700", &keys.len());
}
