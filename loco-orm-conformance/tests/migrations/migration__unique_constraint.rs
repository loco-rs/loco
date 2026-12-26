//! `migration/unique_constraint_test.rb` (PostgreSQL only).
//!
//! `add_unique_constraint` / `remove_unique_constraint` (D229) add and drop a named `UNIQUE`
//! constraint, with `deferrable` (`Deferral::Immediate` or `Deferral::Deferred`) and
//! `using_index`; `t.unique_constraint` does the same inside `create_table`. Reflection reads
//! them back through `db.schema().unique_constraints`. SQLite has no such DDL, so the
//! operations are `Error::Unsupported` there. The schema-scoped row is a gap
//! (`reflect-schema-qualified`).
use loco_orm_conformance::mig::Sym;
use loco_orm_conformance::prelude::*;
use loco_orm_conformance::ser::Ser;

#[tokio::test]
async fn migration__unique_constraint__test_unique_constraints() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let all = tx
        .schema()
        .unique_constraints("test_unique_constraints")
        .await
        .unwrap_or_else(|e| panic!("unique_constraints: {e}"));
    check("L49", &all.len());
    let named = |name: &str| all.iter().find(|c| c.name == name);

    let c = named("test_unique_constraints_position_deferrable_false");
    check("L55", &c.map(|c| c.table.clone()));
    check("L56", &c.map(|c| c.name.clone()));
    check("L57", &c.map(|c| c.columns.clone()));
    check("L58", &c.map(|c| c.deferrable));

    // `deferrable: :immediate` is deferrable and not initially deferred; `:deferred` is.
    let c = named("test_unique_constraints_position_deferrable_immediate");
    check("L55#1", &c.map(|c| c.table.clone()));
    check("L56#1", &c.map(|c| c.name.clone()));
    check("L57#1", &c.map(|c| c.columns.clone()));
    check(
        "L58#1",
        &c.map(|c| {
            Sym::new(if c.deferrable && !c.initially_deferred {
                "immediate"
            } else {
                "other"
            })
        }),
    );

    let c = named("test_unique_constraints_position_deferrable_deferred");
    check("L55#2", &c.map(|c| c.table.clone()));
    check("L56#2", &c.map(|c| c.name.clone()));
    check("L57#2", &c.map(|c| c.columns.clone()));
    check(
        "L58#2",
        &c.map(|c| {
            Sym::new(if c.deferrable && c.initially_deferred {
                "deferred"
            } else {
                "other"
            })
        }),
    );

    let c = named("test_unique_constraints_position_nulls_not_distinct");
    check("L63", &c.map(|c| c.table.clone()));
    check("L64", &c.map(|c| c.name.clone()));
    check("L65", &c.map(|c| c.columns.clone()));
    check("L66", &c.map(|c| c.nulls_not_distinct));
}

#[tokio::test]
async fn migration__unique_constraint__test_unique_constraints_scoped_to_schemas() {
    if rails_skipped() {
        return;
    }
    let mut m = sections().await;
    m.apply(|s| {
        s.add_unique_constraint("sections", ["position"]);
    })
    .await
    .unwrap_or_else(|e| panic!("add_unique_constraint: {e}"));
    // `assert_no_changes { unique_constraints("sections").size }`: the same-named table in
    // another schema, with its own constraint, is not in `sections`' list.
    let before = constraints(&m).await.len();
    let made = m
        .apply(|s| {
            s.create_schema("test_schema");
            s.create_table("test_schema.sections", |t| {
                t.id();
                t.integer("position").null();
            });
            s.add_unique_constraint("test_schema.sections", ["position"]);
        })
        .await;
    check("L73/0:assert", &made.is_ok());
    check("L73/1:assert_equal", &before);
    check("L73/2:assert", &(before == constraints(&m).await.len()));
    // `ensure drop_schema`.
    m.apply(|s| s.drop_schema("test_schema"))
        .await
        .unwrap_or_else(|e| panic!("drop_schema: {e}"));
}

// ---- `add_unique_constraint` / `remove_unique_constraint` (D229, PostgreSQL) -------------

use loco_orm::reflect::DbUnique;
use loco_orm_conformance::ar::mg::Section;
use loco_orm_conformance::mig::{self, Mig};

/// `setup`: `sections (position integer NOT NULL)`.
async fn sections() -> Mig {
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table("sections", |t| {
            t.id();
            t.integer("position");
        });
    })
    .await
    .unwrap_or_else(|e| panic!("setup: {e}"));
    m
}

/// `connection.unique_constraints("sections")`.
async fn constraints(m: &Mig) -> Vec<DbUnique> {
    m.db()
        .schema()
        .unique_constraints("sections")
        .await
        .unwrap_or_else(|e| panic!("unique_constraints: {e}"))
}

/// `constraint.deferrable`: `false`, `:immediate` or `:deferred`.
fn deferrable(c: &DbUnique) -> serde_json::Value {
    match (c.deferrable, c.initially_deferred) {
        (false, _) => serde_json::json!(false),
        (true, false) => Sym::new("immediate").ser(),
        (true, true) => Sym::new("deferred").ser(),
    }
}

/// What the `add_unique_constraint_*` tests read: how many, the first one's table, name
/// and `deferrable`, each on its own key.
async fn first_constraint(m: &Mig, size: &str, table: &str, name: &str, deferral: &str) {
    let all = constraints(m).await;
    check(size, &all.len());
    let c = all.first();
    check(table, &c.map(|c| c.table.clone()));
    check(name, &c.map(|c| c.name.clone()));
    check(deferral, &c.map(deferrable));
}

#[tokio::test]
async fn migration__unique_constraint__test_add_unique_constraint_without_deferrable() {
    if rails_skipped() {
        return;
    }
    let mut m = sections().await;
    m.apply(|s| {
        s.add_unique_constraint("sections", ["position"]);
    })
    .await
    .unwrap_or_else(|e| panic!("add_unique_constraint: {e}"));
    first_constraint(&m, "L88", "L91", "L92", "L93").await;
}

#[tokio::test]
async fn migration__unique_constraint__test_add_unique_constraint_with_deferrable_false() {
    if rails_skipped() {
        return;
    }
    // `deferrable: false` is the default: no call.
    let mut m = sections().await;
    m.apply(|s| {
        s.add_unique_constraint("sections", ["position"]);
    })
    .await
    .unwrap_or_else(|e| panic!("add_unique_constraint: {e}"));
    first_constraint(&m, "L100", "L103", "L104", "L105").await;
}

#[tokio::test]
async fn migration__unique_constraint__test_add_unique_constraint_with_deferrable_immediate() {
    if rails_skipped() {
        return;
    }
    let mut m = sections().await;
    m.apply(|s| {
        s.add_unique_constraint("sections", ["position"])
            .deferrable_immediate();
    })
    .await
    .unwrap_or_else(|e| panic!("add_unique_constraint: {e}"));
    first_constraint(&m, "L112", "L115", "L116", "L117").await;
}

#[tokio::test]
async fn migration__unique_constraint__test_add_unique_constraint_with_deferrable_deferred() {
    if rails_skipped() {
        return;
    }
    let mut m = sections().await;
    m.apply(|s| {
        s.add_unique_constraint("sections", ["position"])
            .deferrable();
    })
    .await
    .unwrap_or_else(|e| panic!("add_unique_constraint: {e}"));
    first_constraint(&m, "L124", "L127", "L128", "L129").await;
}

#[tokio::test]
async fn migration__unique_constraint__test_add_unique_constraint_with_name_and_using_index() {
    if rails_skipped() {
        return;
    }
    let mut m = sections().await;
    m.apply(|s| {
        s.add_index("sections", ["position"])
            .name("unique_index")
            .unique();
    })
    .await
    .unwrap_or_else(|e| panic!("add_index: {e}"));
    m.apply(|s| {
        s.add_unique_constraint_using_index("sections", "unique_index")
            .name("unique_constraint")
            .deferrable_immediate();
    })
    .await
    .unwrap_or_else(|e| panic!("add_unique_constraint: {e}"));
    first_constraint(&m, "L169", "L172", "L173", "L175").await;
    check(
        "L174",
        &constraints(&m).await.first().map(|c| c.columns.clone()),
    );
}

#[tokio::test]
async fn migration__unique_constraint__test_add_unique_constraint_with_only_using_index() {
    if rails_skipped() {
        return;
    }
    let mut m = sections().await;
    m.apply(|s| {
        s.add_index("sections", ["position"])
            .name("unique_index")
            .unique();
    })
    .await
    .unwrap_or_else(|e| panic!("add_index: {e}"));
    m.apply(|s| {
        s.add_unique_constraint_using_index("sections", "unique_index");
    })
    .await
    .unwrap_or_else(|e| panic!("add_unique_constraint: {e}"));
    first_constraint(&m, "L183", "L186", "L187", "L189").await;
    check(
        "L188",
        &constraints(&m).await.first().map(|c| c.columns.clone()),
    );
}

#[tokio::test]
async fn migration__unique_constraint__test_remove_unique_constraint() {
    if rails_skipped() {
        return;
    }
    let mut m = sections().await;
    m.apply(|s| {
        s.add_unique_constraint("sections", ["position"])
            .name("unique_section_position");
    })
    .await
    .unwrap_or_else(|e| panic!("add_unique_constraint: {e}"));
    check("L202", &constraints(&m).await.len());
    m.apply(|s| s.remove_unique_constraint_named("sections", "unique_section_position"))
        .await
        .unwrap_or_else(|e| panic!("remove_unique_constraint: {e}"));
    let left: Vec<String> = constraints(&m).await.into_iter().map(|c| c.name).collect();
    check("L204", &left);
}

#[tokio::test]
async fn migration__unique_constraint__test_remove_unique_constraint_by_column() {
    if rails_skipped() {
        return;
    }
    let mut m = sections().await;
    m.apply(|s| {
        s.add_unique_constraint("sections", ["position"]);
    })
    .await
    .unwrap_or_else(|e| panic!("add_unique_constraint: {e}"));
    check("L209", &constraints(&m).await.len());
    m.apply(|s| {
        s.remove_unique_constraint("sections", ["position"]);
    })
    .await
    .unwrap_or_else(|e| panic!("remove_unique_constraint: {e}"));
    let left: Vec<String> = constraints(&m).await.into_iter().map(|c| c.name).collect();
    check("L211", &left);
}

#[tokio::test]
async fn migration__unique_constraint__test_remove_non_existing_unique_constraint() {
    if rails_skipped() {
        return;
    }
    let mut m = sections().await;
    let r = m
        .apply(|s| s.remove_unique_constraint_named("sections", "nonexistent"))
        .await;
    check_err("L215", &r);
    let message = r
        .as_ref()
        .err()
        .map(ToString::to_string)
        .unwrap_or_default();
    check_held(
        "L215/2:assert",
        &["assert"],
        message.contains("Table 'sections' has no unique constraint"),
    );
}

#[tokio::test]
async fn migration__unique_constraint__test_renamed_unique_constraint() {
    if rails_skipped() {
        return;
    }
    let mut m = sections().await;
    m.apply(|s| {
        s.add_unique_constraint("sections", ["position"]);
    })
    .await
    .unwrap_or_else(|e| panic!("add_unique_constraint: {e}"));
    m.apply(|s| s.rename_column("sections", "position", "new_position"))
        .await
        .unwrap_or_else(|e| panic!("rename_column: {e}"));
    let all = constraints(&m).await;
    check("L225", &all.len());
    let c = all.first();
    check("L228", &c.map(|c| c.table.clone()));
    check("L229", &c.map(|c| c.columns.clone()));
}

#[tokio::test]
async fn migration__unique_constraint__test_added_deferrable_initially_immediate_unique_constraint()
{
    if rails_skipped() {
        return;
    }
    let mut m = sections().await;
    m.apply(|s| {
        s.add_unique_constraint("sections", ["position"])
            .deferrable_immediate()
            .name("unique_section_position");
    })
    .await
    .unwrap_or_else(|e| panic!("add_unique_constraint: {e}"));
    let section = Section::new()
        .set(Section::position, 1)
        .create()
        .on(m.db())
        .await
        .unwrap_or_else(|e| panic!("Section.create!: {e}"));
    // Initially immediate: the duplicate is refused at once.
    let r: Result<(), loco_orm::Error> = m
        .db()
        .transaction(async |tx| {
            Section::new()
                .set(Section::position, 1)
                .create()
                .on(tx)
                .await?;
            section
                .clone()
                .change()
                .set(Section::position, 2)
                .update()
                .on(tx)
                .await
                .map(|_| ())
        })
        .await;
    check_err("L145", &r);
    // Deferred to the end of the transaction, the rows may collide on the way, and
    // `raise ActiveRecord::Rollback` ends it unkept.
    let rolled: Result<(), loco_orm::Error> = m
        .db()
        .transaction(async |tx| {
            loco_orm::raw::execute("SET CONSTRAINTS unique_section_position DEFERRED")
                .run()
                .on(tx)
                .await?;
            Section::new()
                .set(Section::position, 1)
                .create()
                .on(tx)
                .await?;
            section
                .clone()
                .change()
                .set(Section::position, 2)
                .update()
                .on(tx)
                .await?;
            tx.set_rollback_only();
            Ok(())
        })
        .await;
    // `assert_nothing_raised` records the block's value, `nil`.
    check(
        "L152",
        &mig::returned(rolled.is_ok(), serde_json::Value::Null),
    );
}
