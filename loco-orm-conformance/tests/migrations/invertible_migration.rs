//! `invertible_migration_test.rb`.
//!
//! A Rails migration's `change` is one `Mig::apply` step; `migrate(:up)` is the
//! step applied and `migrate(:down)` is `revert_last` (the runner inverts what the
//! step recorded). Each test runs on a scratch database, so `teardown`'s table
//! drops are not needed.
use loco_orm::migrate::{Change, Migrations, Migrator, Schema};
use loco_orm::raw;
use loco_orm::reflect::Reflect;
use loco_orm_conformance::mig::{Mig, Sym};
use loco_orm_conformance::mig_rec::Rec;
use loco_orm_conformance::prelude::*;

/// `InvertibleMigration#change`.
fn horses(s: &mut Schema) {
    s.create_table("horses", |t| {
        t.id();
        t.text("content").null();
        t.datetime("remind_at").null();
        t.integer("place_id").null();
        t.bigint("parent_id").null();
    });
}

/// The check constraints a migration wrote, without loco-orm's `loco_range_*` integer
/// range checks that SQLite columns carry.
async fn user_checks(m: &mut Mig, table: &str) -> Vec<crate::catx::Check> {
    crate::catx::check_constraints(m, table)
        .await
        .into_iter()
        .filter(|c| !c.name.starts_with("loco_range_"))
        .collect()
}

/// `InvertibleMigration.new.migrate(:up)`.
async fn with_horses() -> Mig {
    let mut m = Mig::new().await;
    m.apply(horses)
        .await
        .unwrap_or_else(|e| panic!("horses: {e}"));
    m
}

/// `LegacyMigration`: `self.up` / `self.down`, no `change`.
struct Legacy;

impl Change for Legacy {
    fn up(&self, s: &mut Schema) {
        s.create_table("horses", |t| {
            t.id();
            t.text("content").null();
            t.datetime("remind_at").null();
        });
    }

    fn down(&self, s: &mut Schema) {
        s.drop_table("horses");
    }
}

/// `LegacyMigration.migrate(..)`: a runner holding only that migration.
fn legacy(m: &Mig) -> Migrator<'_> {
    Migrator::new(m.db(), Migrations::new().add(1, "legacy", Legacy))
}

#[tokio::test]
async fn invertible_migration__test_no_reverse() {
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table("horses", |t| {
            t.id();
            t.text("content").null();
            t.datetime("remind_at").null();
        });
        s.remove_column("horses", "content");
    })
    .await
    .unwrap_or_else(|e| panic!("up: {e}"));
    check_err("L268", &m.revert_last().await);
}

#[tokio::test]
async fn invertible_migration__test_exception_on_removing_index_without_column_option() {
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table("horses", |t| {
            t.id();
            t.string("name").null();
            t.string("color").null();
            t.index(["name", "color"]);
            t.index("color");
        });
    })
    .await
    .unwrap_or_else(|e| panic!("up: {e}"));
    check(
        "L277",
        &m.catalog().index_exists("horses", &["name", "color"]).await,
    );
    m.apply(|s| {
        s.remove_index("horses", ["name", "color"]);
        s.remove_index("horses", "color");
    })
    .await
    .unwrap_or_else(|e| panic!("remove_index: {e}"));
    check(
        "L281",
        &m.catalog().index_exists("horses", &["name", "color"]).await,
    );
    m.revert_last()
        .await
        .unwrap_or_else(|e| panic!("down: {e}"));
    check(
        "L284",
        &m.catalog().index_exists("horses", &["name", "color"]).await,
    );
}

#[tokio::test]
async fn invertible_migration__test_migrate_up() {
    let mut m = with_horses().await;
    check("L290", &m.catalog().table_exists("horses").await);
}

#[tokio::test]
async fn invertible_migration__test_migrate_down() {
    let mut m = with_horses().await;
    m.revert_last()
        .await
        .unwrap_or_else(|e| panic!("down: {e}"));
    check("L297", &m.catalog().table_exists("horses").await);
}

#[tokio::test]
async fn invertible_migration__test_migrate_revert() {
    let mut m = with_horses().await;
    // `InvertibleRevertMigration`: `revert { create_table "horses" … }`.
    m.apply(|s| {
        s.revert(|s| {
            s.create_table("horses", |t| {
                t.id();
                t.text("content").null();
                t.datetime("remind_at").null();
            });
        });
    })
    .await
    .unwrap_or_else(|e| panic!("revert up: {e}"));
    check("L305", &m.catalog().table_exists("horses").await);
    m.revert_last()
        .await
        .unwrap_or_else(|e| panic!("revert down: {e}"));
    check("L307", &m.catalog().table_exists("horses").await);
    m.revert_last()
        .await
        .unwrap_or_else(|e| panic!("down: {e}"));
    check("L309", &m.catalog().table_exists("horses").await);
}

#[tokio::test]
async fn invertible_migration__test_migrate_revert_transaction() {
    let mut m = Mig::new().await;
    // `transaction do super end`: the runner already runs a step in a transaction.
    m.apply(horses).await.unwrap_or_else(|e| panic!("up: {e}"));
    check("L365", &m.catalog().table_exists("horses").await);
    m.revert_last()
        .await
        .unwrap_or_else(|e| panic!("down: {e}"));
    check("L367", &m.catalog().table_exists("horses").await);
}

#[tokio::test]
async fn invertible_migration__test_migrate_revert_change_column_default() {
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table("horses", |t| {
            t.id();
            t.string("name").null().default("Sekitoba");
        });
    })
    .await
    .unwrap_or_else(|e| panic!("up: {e}"));
    let default = m
        .catalog()
        .column("horses", "name")
        .await
        .map(|c| c.default);
    check("L374", &default);
    m.apply(|s| s.change_column_default("horses", "name", "Sekitoba", "Diomed"))
        .await
        .unwrap_or_else(|e| panic!("change_default: {e}"));
    let default = m
        .catalog()
        .column("horses", "name")
        .await
        .map(|c| c.default);
    check("L379", &default);
    m.revert_last()
        .await
        .unwrap_or_else(|e| panic!("down: {e}"));
    let default = m
        .catalog()
        .column("horses", "name")
        .await
        .map(|c| c.default);
    check("L383", &default);
}

#[tokio::test]
async fn invertible_migration__test_migrate_enable_and_disable_extension() {
    // Rails guard: invertible_migration_test.rb:418 `if current_adapter?(:PostgreSQLAdapter)` around the test (extensions are a PostgreSQL feature); the manifest row says `dialects = ["postgres"]`.
    if rails_skipped() {
        return;
    }
    let mut m = Mig::new().await;
    let available = crate::catx::extension_available(&mut m, "hstore").await;
    check("L425", &available);
    // migration1 (`InvertibleMigration`), migration2 (`DisableExtension1`).
    m.apply(horses)
        .await
        .unwrap_or_else(|e| panic!("horses: {e}"));
    m.apply(|s| s.enable_extension("hstore"))
        .await
        .unwrap_or_else(|e| panic!("enable_extension: {e}"));
    let enabled = crate::catx::extension_enabled(&mut m, "hstore").await;
    check("L429", &enabled);
    // migration3 (`DisableExtension2`): `disable_extension "hstore", force: :cascade`.
    m.apply(|s| s.disable_extension_cascade("hstore"))
        .await
        .unwrap_or_else(|e| panic!("disable_extension: {e}"));
    let enabled = crate::catx::extension_enabled(&mut m, "hstore").await;
    check("L432", &enabled);
    m.revert_last()
        .await
        .unwrap_or_else(|e| panic!("migration3 down: {e}"));
    let enabled = crate::catx::extension_enabled(&mut m, "hstore").await;
    check("L435", &enabled);
    m.revert_last()
        .await
        .unwrap_or_else(|e| panic!("migration2 down: {e}"));
    let enabled = crate::catx::extension_enabled(&mut m, "hstore").await;
    check("L438", &enabled);
}

#[tokio::test]
async fn invertible_migration__test_migrate_revert_drop_table() {
    let mut m = with_horses().await;
    check("L448", &m.catalog().table_exists("horses").await);
    m.apply(|s| {
        s.drop_table_with("horses", |t| {
            t.id();
            t.string("name").null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("drop: {e}"));
    check("L452", &m.catalog().table_exists("horses").await);
    m.revert_last()
        .await
        .unwrap_or_else(|e| panic!("down: {e}"));
    check("L455", &m.catalog().table_exists("horses").await);
}

#[tokio::test]
async fn invertible_migration__test_legacy_up() {
    let mut m = Mig::new().await;
    legacy(&m).up().await.unwrap_or_else(|e| panic!("up: {e}"));
    check("L484", &m.catalog().table_exists("horses").await);
}

#[tokio::test]
async fn invertible_migration__test_legacy_down() {
    let mut m = Mig::new().await;
    legacy(&m).up().await.unwrap_or_else(|e| panic!("up: {e}"));
    legacy(&m)
        .down(1)
        .await
        .unwrap_or_else(|e| panic!("down: {e}"));
    check("L490", &m.catalog().table_exists("horses").await);
}

#[tokio::test]
async fn invertible_migration__test_up() {
    let mut m = Mig::new().await;
    legacy(&m).up().await.unwrap_or_else(|e| panic!("up: {e}"));
    check("L495", &m.catalog().table_exists("horses").await);
}

#[tokio::test]
async fn invertible_migration__test_down() {
    let mut m = Mig::new().await;
    legacy(&m).up().await.unwrap_or_else(|e| panic!("up: {e}"));
    legacy(&m)
        .down(1)
        .await
        .unwrap_or_else(|e| panic!("down: {e}"));
    check("L501", &m.catalog().table_exists("horses").await);
}

#[tokio::test]
async fn invertible_migration__test_migrate_revert_add_index_with_name() {
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table("horses", |t| {
            t.id();
            t.string("content").null();
            t.datetime("remind_at").null();
        });
        s.add_index("horses", "content");
    })
    .await
    .unwrap_or_else(|e| panic!("up1: {e}"));
    m.apply(|s| {
        s.add_index("horses", "content").name("horses_index_named");
    })
    .await
    .unwrap_or_else(|e| panic!("up2: {e}"));
    m.revert_last()
        .await
        .unwrap_or_else(|e| panic!("down: {e}"));
    check(
        "L532",
        &m.catalog().index_exists("horses", &["content"]).await,
    );
    let named = m
        .catalog()
        .indexes("horses")
        .await
        .iter()
        .any(|i| i.name == "horses_index_named");
    check("L534", &named);
}

#[tokio::test]
async fn invertible_migration__test_migrate_revert_add_index_without_name_on_expression() {
    let mut m = with_horses().await;
    m.apply(|s| {
        s.add_index("horses", ["remind_at", "place_id"]);
    })
    .await
    .unwrap_or_else(|e| panic!("up: {e}"));
    check(
        "L544",
        &m.catalog()
            .index_exists("horses", &["remind_at", "place_id"])
            .await,
    );
    m.revert_last()
        .await
        .unwrap_or_else(|e| panic!("down: {e}"));
    check(
        "L549",
        &m.catalog()
            .index_exists("horses", &["remind_at", "place_id"])
            .await,
    );
}

#[tokio::test]
async fn invertible_migration__test_migrate_revert_add_foreign_key_with_invalid_option() {
    let mut m = with_horses().await;
    m.apply(|s| {
        s.add_foreign_key("horses", "horses").column("parent_id");
    })
    .await
    .unwrap_or_else(|e| panic!("up: {e}"));
    check("L589", &m.catalog().foreign_keys("horses").await.len());
    m.revert_last()
        .await
        .unwrap_or_else(|e| panic!("down: {e}"));
    // `assert_empty`: the list itself, compared with `[]`.
    let remaining: Vec<String> = m
        .catalog()
        .foreign_keys("horses")
        .await
        .into_iter()
        .map(|f| f.to_table)
        .collect();
    check("L592", &remaining);
}

#[tokio::test]
async fn invertible_migration__test_revert_order() {
    let _cx = Cx::new(&[]).await;
    let mut s = Schema::new();
    s.create_table("apples", |t| {
        t.string("name");
    });
    s.revert(|s| {
        s.create_table("bananas", |t| {
            t.string("name");
        });
        s.revert(|s| {
            s.create_table("clementines", |_| {});
            s.create_table("dates", |_| {});
        });
        s.create_table("elderberries", |_| {});
    });
    s.revert(|s| {
        s.create_table("figs", |_| {});
        s.create_table("grapes", |_| {});
    });
    let rec = Rec {
        strings: true,
        keyed: true,
        block: Some(459),
        empty_blocks: false,
        empty_opts: false,
        column_sym: false,
        ty: None,
    };
    let commands: Vec<_> = s.recorded().iter().map(|op| rec.cmd(op)).collect();
    check("L476", &commands);
}

#[tokio::test]
async fn invertible_migration__test_migrate_revert_change_table() {
    let mut m = with_horses().await;
    // `t.column :name, :string; t.remove :remind_at, type: :datetime` in
    // `change_table`: `TableBuilder::remove` is irreversible (GAPS-PP), so the typed
    // `remove_column_with` gives the same reversible step.
    m.apply(|s| {
        s.add_column("horses", "name", |c| {
            c.string().null();
        });
        s.remove_column_with("horses", "remind_at", |c| {
            c.datetime().null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("up: {e}"));
    check(
        "L316",
        &m.catalog().column("horses", "remind_at").await.is_some(),
    );
    m.revert_last()
        .await
        .unwrap_or_else(|e| panic!("down: {e}"));
    check(
        "L318",
        &m.catalog().column("horses", "remind_at").await.is_some(),
    );
}

#[tokio::test]
async fn invertible_migration__test_migrations_can_handle_foreign_keys_to_specific_tables() {
    let mut m = with_horses().await;
    m.apply(|s| {
        s.create_table("developers", |t| {
            t.id();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("developers: {e}"));
    // `t.references :owner, foreign_key: { to_table: :developers }`.
    m.apply(|s| {
        s.change_table("horses", |t| {
            t.references("owner_id", "developers").null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("up: {e}"));
    check(
        "L519",
        &m.catalog().column("horses", "owner_id").await.is_some(),
    );
    m.revert_last()
        .await
        .unwrap_or_else(|e| panic!("down: {e}"));
    check(
        "L521",
        &m.catalog().column("horses", "owner_id").await.is_some(),
    );
}

#[tokio::test]
async fn invertible_migration__test_migrate_revert_add_check_constraint_with_invalid_option() {
    let mut m = with_horses().await;
    // `add_check_constraint :horses, "place_id > 0", invalid: :option`: loco-orm has no
    // free-form options to be invalid, so the constraint is added as named.
    m.apply(|s| {
        s.add_check_constraint("horses", "place_id_positive", "place_id > 0");
    })
    .await
    .unwrap_or_else(|e| panic!("up: {e}"));
    // SQLite also holds loco-orm's own `loco_range_*` integer-range checks.
    check("L601", &user_checks(&mut m, "horses").await.len());
    m.revert_last()
        .await
        .unwrap_or_else(|e| panic!("down: {e}"));
    let left: Vec<String> = user_checks(&mut m, "horses")
        .await
        .into_iter()
        .map(|c| c.name)
        .collect();
    check("L604", &left);
}

/// `InvertibleMigration` as a migration object.
struct Invertible;

impl Change for Invertible {
    fn change(&self, s: &mut Schema) {
        horses(s);
    }
}

/// What a callback in `InvertibleByPartsMigration` does: `received << dir`, with
/// `table_exists?("horses")` / `("new_horses")` read by the same statement (it
/// fails when either table is missing).
fn receive(dir: &str) -> String {
    format!(
        "INSERT INTO received (dir, horses, new_horses) \
         SELECT '{dir}', (SELECT COUNT(*) FROM horses), (SELECT COUNT(*) FROM new_horses)"
    )
}

/// `received`, in order: each callback's direction and whether it saw both tables.
async fn received(m: &Mig) -> Vec<(String, bool)> {
    raw::query::<(String, i64, i64)>("SELECT dir, horses, new_horses FROM received ORDER BY id")
        .all()
        .on(m.db())
        .await
        .unwrap_or_else(|e| panic!("received: {e}"))
        .into_iter()
        .map(|(dir, horses, new_horses)| (dir, horses >= 0 && new_horses >= 0))
        .collect()
}

/// The `assert migration.connection.table_exists?(..)` pair inside each callback,
/// for the callbacks from `from` on.
fn check_callbacks(rows: &[(String, bool)], from: usize) {
    for (_, seen) in rows.iter().skip(from) {
        check("L326", seen);
        check("L327", seen);
    }
}

fn dirs(rows: &[(String, bool)]) -> Vec<Sym> {
    rows.iter().map(|(dir, _)| Sym::new(dir)).collect()
}

#[tokio::test]
async fn invertible_migration__test_migrate_revert_by_part() {
    let mut m = with_horses().await;
    // The test's `received` array is a table the callbacks append to.
    m.apply(|s| {
        s.create_table("received", |t| {
            t.id();
            t.string("dir");
            t.bigint("horses");
            t.bigint("new_horses");
        });
    })
    .await
    .unwrap_or_else(|e| panic!("received: {e}"));
    // `InvertibleByPartsMigration`: `@test.yield :both` runs in both directions, so
    // it is the first statement of each block.
    m.apply(|s| {
        s.create_table("new_horses", |t| {
            t.id();
            t.string("breed").null();
        });
        s.reversible(|dir| {
            dir.up(|s| {
                s.execute(&receive("both"));
                s.execute(&receive("up"));
            });
            dir.down(|s| {
                s.execute(&receive("both"));
                s.execute(&receive("down"));
            });
        });
        s.revert(|s| {
            s.create_table("horses", |t| {
                t.id();
                t.text("content").null();
                t.datetime("remind_at").null();
            });
        });
    })
    .await
    .unwrap_or_else(|e| panic!("up: {e}"));
    let rows = received(&m).await;
    check_callbacks(&rows, 0);
    check("L331", &dirs(&rows));
    check("L332", &m.catalog().table_exists("horses").await);
    check("L333", &m.catalog().table_exists("new_horses").await);
    m.revert_last()
        .await
        .unwrap_or_else(|e| panic!("down: {e}"));
    let rows = received(&m).await;
    check_callbacks(&rows, 2);
    check("L335", &dirs(&rows));
    check("L336", &m.catalog().table_exists("horses").await);
    check("L337", &m.catalog().table_exists("new_horses").await);
}

/// `RevertWholeMigration.new(klass)`: `revert @migration`.
struct RevertWhole<M>(M);

impl<M: Change> Change for RevertWhole<M> {
    fn change(&self, s: &mut Schema) {
        s.revert_migration(&self.0);
    }
}

/// One pass of `test_migrate_revert_whole_migration`'s loop: `InvertibleMigration`
/// is version 1, `RevertWholeMigration.new(klass)` version 2.
async fn revert_whole(m: &mut Mig, klass: impl Change) {
    let db = m.db().clone();
    let runner = Migrator::new(
        &db,
        Migrations::new().add(1, "invertible", Invertible).add(
            2,
            "revert_whole",
            RevertWhole(klass),
        ),
    );
    runner.up().await.unwrap_or_else(|e| panic!("up: {e}"));
    check("L346", &m.catalog().table_exists("horses").await);
    runner
        .down(1)
        .await
        .unwrap_or_else(|e| panic!("revert.down: {e}"));
    check("L348", &m.catalog().table_exists("horses").await);
    runner.down(1).await.unwrap_or_else(|e| panic!("down: {e}"));
    check("L350", &m.catalog().table_exists("horses").await);
}

#[tokio::test]
async fn invertible_migration__test_migrate_revert_whole_migration() {
    let mut m = Mig::new().await;
    revert_whole(&mut m, Legacy).await;
    revert_whole(&mut m, Invertible).await;
}

/// `InvertibleRevertMigration`: `revert { create_table "horses" … }`.
struct InvertibleRevert;

impl Change for InvertibleRevert {
    fn change(&self, s: &mut Schema) {
        s.revert(|s| {
            s.create_table("horses", |t| {
                t.id();
                t.text("content").null();
                t.datetime("remind_at").null();
            });
        });
    }
}

/// `NestedRevertWholeMigration.new(klass)`: `revert { revert @migration }`.
struct NestedRevertWhole<M>(M);

impl<M: Change> Change for NestedRevertWhole<M> {
    fn change(&self, s: &mut Schema) {
        s.revert(|s| s.revert_migration(&self.0));
    }
}

/// `migration.migrate :down`, then `:up`, on a migration never run: the runner takes a
/// version down only once it is applied, so this runs `migration`'s `down` as its
/// `up` and its `up` as its `down`.
struct DownFirst<M>(M);

impl<M: Change> Change for DownFirst<M> {
    fn up(&self, s: &mut Schema) {
        self.0.down(s);
    }

    fn down(&self, s: &mut Schema) {
        self.0.up(s);
    }
}

#[tokio::test]
async fn invertible_migration__test_migrate_nested_revert_whole_migration() {
    let mut m = Mig::new().await;
    let db = m.db().clone();
    let runner = Migrator::new(
        &db,
        Migrations::new().add(1, "nested", DownFirst(NestedRevertWhole(InvertibleRevert))),
    );
    runner.up().await.unwrap_or_else(|e| panic!("down: {e}"));
    check("L357", &m.catalog().table_exists("horses").await);
    runner.down(1).await.unwrap_or_else(|e| panic!("up: {e}"));
    check("L359", &m.catalog().table_exists("horses").await);
}

/// A horse's `oldie`, read back (`horse.reload.oldie`).
async fn oldie(m: &Mig, id: i64) -> i64 {
    raw::query::<(i64,)>(&format!("SELECT oldie FROM horses WHERE id = {id}"))
        .one()
        .on(m.db())
        .await
        .unwrap_or_else(|e| panic!("oldie: {e}"))
        .0
}

/// `Horse.create`: its id.
async fn create_horse(m: &Mig) -> i64 {
    m.execute("INSERT INTO horses (content) VALUES (NULL)")
        .await
        .unwrap_or_else(|e| panic!("Horse.create: {e}"));
    raw::query::<(i64,)>("SELECT MAX(id) FROM horses")
        .one()
        .on(m.db())
        .await
        .unwrap_or_else(|e| panic!("id: {e}"))
        .0
}

#[tokio::test]
async fn invertible_migration__test_up_only() {
    let mut m = with_horses().await;
    let horse1 = create_horse(&m).await;
    // `UpOnlyMigration`.
    m.apply(|s| {
        s.add_column("horses", "oldie", |c| {
            c.integer().null().default(0);
        });
        s.up_only(|s| s.execute("update horses set oldie = 1"));
    })
    .await
    .unwrap_or_else(|e| panic!("up: {e}"));
    let horse2 = create_horse(&m).await;
    check("L562", &oldie(&m, horse1).await);
    check("L563", &oldie(&m, horse2).await);
    m.revert_last()
        .await
        .unwrap_or_else(|e| panic!("down: {e}"));
    check(
        "L567",
        &m.catalog().column("horses", "oldie").await.is_some(),
    );
}

/// `connection.unique_constraints(:horses)`.
async fn horse_uniques(m: &Mig) -> Vec<loco_orm::reflect::DbUnique> {
    m.db()
        .schema()
        .unique_constraints("horses")
        .await
        .unwrap_or_else(|e| panic!("unique_constraints: {e}"))
}

#[tokio::test]
async fn invertible_migration__test_migrate_revert_add_unique_constraint_with_invalid_option() {
    if rails_skipped() {
        return;
    }
    let mut m = with_horses().await;
    // `add_unique_constraint :horses, :place_id, invalid: :option`: loco-orm has no
    // free-form options to be invalid.
    m.apply(|s| {
        s.add_unique_constraint("horses", ["place_id"]);
    })
    .await
    .unwrap_or_else(|e| panic!("up: {e}"));
    check("L577", &horse_uniques(&m).await.len());
    m.revert_last()
        .await
        .unwrap_or_else(|e| panic!("down: {e}"));
    let left: Vec<String> = horse_uniques(&m)
        .await
        .into_iter()
        .map(|c| c.name)
        .collect();
    check("L580", &left);
}

/// `Horse.columns_hash["name"].comment`.
async fn name_comment(m: &Mig) -> Option<String> {
    m.db()
        .schema()
        .column("horses", "name")
        .await
        .unwrap_or_else(|e| panic!("column: {e}"))
        .and_then(|c| c.comment)
}

/// `connection.table_comment("horses")`.
async fn table_comment(m: &Mig) -> Option<String> {
    m.db()
        .schema()
        .table("horses")
        .await
        .unwrap_or_else(|e| panic!("table: {e}"))
        .and_then(|t| t.comment)
}

#[tokio::test]
async fn invertible_migration__test_migrate_revert_change_column_comment() {
    if rails_skipped() {
        return;
    }
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table("horses", |t| {
            t.id();
            t.string("name").null().comment("Sekitoba");
        });
    })
    .await
    .unwrap_or_else(|e| panic!("up: {e}"));
    check("L391", &name_comment(&m).await);
    m.apply(|s| s.change_column_comment("horses", "name", Some("Sekitoba"), Some("Diomed")))
        .await
        .unwrap_or_else(|e| panic!("up: {e}"));
    check("L396", &name_comment(&m).await);
    m.revert_last()
        .await
        .unwrap_or_else(|e| panic!("down: {e}"));
    check("L400", &name_comment(&m).await);
}

#[tokio::test]
async fn invertible_migration__test_migrate_revert_change_table_comment() {
    if rails_skipped() {
        return;
    }
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table("horses", |t| {
            t.comment("Sekitoba");
            t.id();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("up: {e}"));
    check("L407", &table_comment(&m).await);
    m.apply(|s| s.change_table_comment("horses", Some("Sekitoba"), Some("Diomed")))
        .await
        .unwrap_or_else(|e| panic!("up: {e}"));
    check("L411", &table_comment(&m).await);
    m.revert_last()
        .await
        .unwrap_or_else(|e| panic!("down: {e}"));
    check("L414", &table_comment(&m).await);
}

// ---- a table name prefix and suffix (D229) -----------------------------------------------

#[tokio::test]
async fn invertible_migration__test_migrate_down_with_table_name_prefix() {
    use loco_orm::migrate::{Migrations, Migrator, TableNames};
    use loco_orm_conformance::mig::Step;
    let mut m = Mig::new().await;
    let names = TableNames::new("p_", "_s");
    let migrator = Migrator::new(
        m.db(),
        Migrations::new()
            .table_names(&names)
            .add(1, "invertible", Step::new(horses)),
    );
    migrator
        .up()
        .await
        .unwrap_or_else(|e| panic!("migrate up: {e}"));
    migrator
        .down(1)
        .await
        .unwrap_or_else(|e| panic!("migrate down: {e}"));
    // `assert_nothing_raised { migration.migrate(:down) }` records `nil`.
    let gone = !m.catalog().table_exists("p_horses_s").await;
    check(
        "L509",
        &loco_orm_conformance::mig::returned(gone, serde_json::Value::Null),
    );
    check("L510", &m.catalog().table_exists("p_horses_s").await);
}
