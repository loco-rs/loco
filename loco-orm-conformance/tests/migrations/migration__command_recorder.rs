//! `migration/command_recorder_test.rb`.
//!
//! Rails' `CommandRecorder` is loco-orm's `Schema`: a migration body records
//! operations and nothing touches the database (§10.1, D72.3). `record :verb,
//! [args]` is the matching `Schema` call; `revert { … }` is `Schema::revert`;
//! `inverse_of` raising `IrreversibleMigration` is `Migrations::check_reversible`
//! failing with `Error::Irreversible`. Recorded commands are projected with
//! `mig::command` (`"drop_table x"` -> `[:drop_table, [:x], nil]`).
use loco_orm::migrate::OnDelete;
use loco_orm::migrate::Schema;
use loco_orm_conformance::mig;
use loco_orm_conformance::mig_rec::{reverted_ops, Rec};
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn migration__command_recorder__test_irreversible_commands_raise_exception() {
    let _cx = Cx::new(&[]).await;
    // `@recorder.revert { @recorder.execute "some sql" }`
    let r = mig::check_reversible(|s| s.execute("some sql"));
    check_err("L52", &r);
}

#[tokio::test]
async fn migration__command_recorder__test_record() {
    let _cx = Cx::new(&[]).await;
    // `@recorder.record :create_table, [:system_settings]`
    let mut s = Schema::new();
    s.create_table("system_settings", |t| {
        t.id();
    });
    check("L59", &s.operations().len());
}

#[tokio::test]
async fn migration__command_recorder__test_invert_create_table() {
    let _cx = Cx::new(&[]).await;
    let ops = mig::reverted(|s| {
        s.create_table("system_settings", |t| {
            t.id();
        });
    });
    check("L145", &ops.first().map(|d| mig::command(d)));
}

#[tokio::test]
async fn migration__command_recorder__test_invert_drop_table_without_a_block_nor_option() {
    let _cx = Cx::new(&[]).await;
    // `inverse_of :drop_table, [:people_reminders]`: `drop_table` without a
    // definition (`drop_table_with`) has no inverse.
    let r = mig::check_reversible(|s| s.drop_table("people_reminders"));
    check_err("L175", &r);
}

#[tokio::test]
async fn migration__command_recorder__test_invert_change_column() {
    let _cx = Cx::new(&[]).await;
    // `inverse_of :change_column, [:table, :column, :type, {}]`: no `.from(..)`.
    let r = mig::check_reversible(|s| {
        s.change_column("table", "column", |c| {
            c.string();
        });
    });
    check_err("L232", &r);
}

#[tokio::test]
async fn migration__command_recorder__test_invert_add_enum_value() {
    let _cx = Cx::new(&[]).await;
    let r = mig::check_reversible(|s| s.add_enum_value("dog_breed", "beagle"));
    check_err("L603", &r);
}

/// `Rec` with symbol names and no block.
const SYM: Rec = Rec {
    strings: false,
    block: None,
    empty_blocks: false,
    empty_opts: false,
    column_sym: false,
    keyed: false,
    ty: None,
};

/// The command Rails would record for the one operation `f` records, reverted.
fn inverse(rec: Rec, f: impl FnOnce(&mut Schema)) -> Option<serde_json::Value> {
    reverted_ops(f).first().map(|op| rec.cmd(op))
}

#[tokio::test]
async fn migration__command_recorder__test_inverted_commands_are_reversed() {
    let _cx = Cx::new(&[]).await;
    let ops = reverted_ops(|s| {
        s.create_table("hello", |t| {
            t.id();
        });
        s.create_table("world", |t| {
            t.id();
        });
    });
    // `commands.map { |_cmd, args, _block| args }`
    let tables: Vec<_> = ops.iter().map(|op| SYM.cmd(op)[1].clone()).collect();
    check("L68", &tables);
}

#[tokio::test]
async fn migration__command_recorder__test_revert_order() {
    let _cx = Cx::new(&[]).await;
    // `block = Proc.new { |t| t.string :name }`: a table with a column.
    let rec = Rec {
        strings: true,
        keyed: true,
        block: Some(72),
        ..SYM
    };
    let mut s = Schema::new();
    s.create_table("apples", |t| {
        t.string("name");
    });
    s.revert(|s| {
        s.create_table("bananas", |t| {
            t.string("name");
        });
        s.revert(|s| {
            s.create_table("clementines", |t| {
                t.string("name");
            });
            s.create_table("dates", |_| {});
        });
        s.create_table("elderberries", |_| {});
    });
    s.revert(|s| {
        s.create_table("figs", |t| {
            t.string("name");
        });
        s.create_table("grapes", |_| {});
    });
    let commands: Vec<_> = s.recorded().iter().map(|op| rec.cmd(op)).collect();
    check("L88", &commands);
}

#[tokio::test]
async fn migration__command_recorder__test_invert_change_table() {
    let _cx = Cx::new(&[]).await;
    let ops = reverted_ops(|s| {
        s.change_table("fruits", |t| {
            t.string("name");
            t.rename("kind", "cultivar");
        });
    });
    let commands: Vec<_> = ops.iter().map(|op| SYM.cmd(op)).collect();
    check("L102", &commands);
    let r = mig::check_reversible(|s| {
        s.change_table("fruits", |t| t.remove("kind"));
    });
    check_err("L107", &r);
}

#[tokio::test]
async fn migration__command_recorder__test_invert_create_table_with_options_and_block() {
    let _cx = Cx::new(&[]).await;
    // `create_table :people_reminders, id: false, &block` with an empty block.
    let rec = Rec {
        block: Some(157),
        empty_blocks: true,
        ..SYM
    };
    let drop_table = inverse(rec, |s| s.create_table("people_reminders", |_| {}));
    check("L159", &drop_table);
}

#[tokio::test]
async fn migration__command_recorder__test_invert_drop_table() {
    let _cx = Cx::new(&[]).await;
    let rec = Rec {
        block: Some(163),
        empty_blocks: true,
        ..SYM
    };
    let create_table = inverse(rec, |s| s.drop_table_with("people_reminders", |_| {}));
    check("L165", &create_table);
}

#[tokio::test]
async fn migration__command_recorder__test_invert_rename_table() {
    let _cx = Cx::new(&[]).await;
    let rename = inverse(SYM, |s| s.rename_table("old", "new"));
    check("L218", &rename);
}

#[tokio::test]
async fn migration__command_recorder__test_invert_change_column_default_with_from_and_to() {
    let _cx = Cx::new(&[]).await;
    let change = inverse(SYM, |s| {
        s.change_default("table", "column", "old_value", "new_value");
    });
    check("L245", &change);
}

#[tokio::test]
async fn migration__command_recorder__test_invert_change_column_default_with_from_and_to_with_boolean(
) {
    let _cx = Cx::new(&[]).await;
    let change = inverse(SYM, |s| s.change_default("table", "column", true, false));
    check("L250", &change);
}

#[tokio::test]
async fn migration__command_recorder__test_invert_change_column_null() {
    let _cx = Cx::new(&[]).await;
    let add = inverse(SYM, |s| {
        s.change_null("table", "column", true);
    });
    check("L289", &add);
}

#[tokio::test]
async fn migration__command_recorder__test_invert_remove_column_without_type() {
    let _cx = Cx::new(&[]).await;
    // `remove_column` without `remove_column_with`'s definition has no inverse.
    let r = mig::check_reversible(|s| s.remove_column("table", "column"));
    check_err("L298", &r);
}

#[tokio::test]
async fn migration__command_recorder__test_invert_remove_column_with_options_but_no_type() {
    let _cx = Cx::new(&[]).await;
    // `{ null: false }` is an option, not a type: loco-orm's `remove_column` has no
    // options, so this is the same call.
    let r = mig::check_reversible(|s| s.remove_column("table", "column"));
    check_err("L304", &r);
}

#[tokio::test]
async fn migration__command_recorder__test_invert_rename_column() {
    let _cx = Cx::new(&[]).await;
    let rename = inverse(SYM, |s| s.rename_column("table", "old", "new"));
    check("L311", &rename);
}

#[tokio::test]
async fn migration__command_recorder__test_invert_add_index() {
    let _cx = Cx::new(&[]).await;
    let remove = inverse(SYM, |s| {
        s.add_index("table", ["one", "two"]);
    });
    check("L316", &remove);
}

#[tokio::test]
async fn migration__command_recorder__test_invert_add_index_with_name() {
    let _cx = Cx::new(&[]).await;
    let remove = inverse(SYM, |s| {
        s.add_index("table", ["one", "two"]).name("new_index");
    });
    check("L321", &remove);
}

#[tokio::test]
async fn migration__command_recorder__test_invert_add_index_with_algorithm_option() {
    let _cx = Cx::new(&[]).await;
    let remove = inverse(SYM, |s| {
        s.add_index("table", "one").concurrently();
    });
    check("L326", &remove);
}

#[tokio::test]
async fn migration__command_recorder__test_invert_remove_index() {
    let _cx = Cx::new(&[]).await;
    let add = inverse(SYM, |s| {
        s.remove_index("table", "one");
    });
    check("L353", &add);
}

#[tokio::test]
async fn migration__command_recorder__test_invert_remove_index_with_name() {
    let _cx = Cx::new(&[]).await;
    let add = inverse(SYM, |s| {
        s.remove_index("table", ["one", "two"]).name("new_index");
    });
    check("L368", &add);
}

#[tokio::test]
async fn migration__command_recorder__test_invert_remove_index_with_no_special_options() {
    let _cx = Cx::new(&[]).await;
    let add = inverse(SYM, |s| {
        s.remove_index("table", ["one", "two"]);
    });
    check("L373", &add);
}

#[tokio::test]
async fn migration__command_recorder__test_invert_add_belongs_to_alias() {
    let _cx = Cx::new(&[]).await;
    // `add_belongs_to :table, :user` is `add_reference`, and Rails adds no key.
    let remove = inverse(SYM, |s| {
        s.add_reference("table", "user_id", "users")
            .foreign_key(false);
    });
    check("L404", &remove);
}

#[tokio::test]
async fn migration__command_recorder__test_invert_remove_belongs_to_alias() {
    let _cx = Cx::new(&[]).await;
    let add = inverse(SYM, |s| {
        s.remove_reference("table", "user_id", "users")
            .foreign_key(false);
    });
    check("L419", &add);
}

#[tokio::test]
async fn migration__command_recorder__test_invert_remove_reference_with_index_and_foreign_key() {
    let _cx = Cx::new(&[]).await;
    let add = inverse(SYM, |s| {
        s.remove_reference("table", "taggable_id", "taggables");
    });
    check("L414", &add);
}

#[tokio::test]
async fn migration__command_recorder__test_invert_add_foreign_key() {
    let _cx = Cx::new(&[]).await;
    let enable = inverse(SYM, |s| {
        s.add_foreign_key("dogs", "person_id", "people", "id");
    });
    check("L444", &enable);
}

#[tokio::test]
async fn migration__command_recorder__test_invert_remove_foreign_key() {
    let _cx = Cx::new(&[]).await;
    let enable = inverse(SYM, |s| {
        s.remove_foreign_key("dogs", "person_id", "people", "id");
    });
    check("L449", &enable);
}

#[tokio::test]
async fn migration__command_recorder__test_invert_add_foreign_key_with_column() {
    let _cx = Cx::new(&[]).await;
    let enable = inverse(SYM, |s| {
        s.add_foreign_key("dogs", "owner_id", "people", "id");
    });
    check("L454", &enable);
}

#[tokio::test]
async fn migration__command_recorder__test_invert_remove_foreign_key_with_column() {
    let _cx = Cx::new(&[]).await;
    let enable = inverse(SYM, |s| {
        s.remove_foreign_key("dogs", "owner_id", "people", "id");
    });
    check("L459", &enable);
}

#[tokio::test]
async fn migration__command_recorder__test_invert_add_foreign_key_with_column_and_name() {
    let _cx = Cx::new(&[]).await;
    let enable = inverse(SYM, |s| {
        s.add_foreign_key("dogs", "owner_id", "people", "id")
            .name("fk");
    });
    check("L469", &enable);
}

#[tokio::test]
async fn migration__command_recorder__test_invert_remove_foreign_key_with_column_and_name() {
    let _cx = Cx::new(&[]).await;
    let enable = inverse(SYM, |s| {
        s.remove_foreign_key("dogs", "owner_id", "people", "id")
            .name("fk");
    });
    check("L474", &enable);
}

#[tokio::test]
async fn migration__command_recorder__test_invert_remove_foreign_key_with_primary_key() {
    let _cx = Cx::new(&[]).await;
    let enable = inverse(SYM, |s| {
        s.remove_foreign_key("dogs", "person_id", "people", "person_id");
    });
    check("L479", &enable);
}

#[tokio::test]
async fn migration__command_recorder__test_invert_remove_foreign_key_with_primary_key_and_to_table_in_options(
) {
    let _cx = Cx::new(&[]).await;
    let enable = inverse(SYM, |s| {
        s.remove_foreign_key("dogs", "person_id", "people", "uuid");
    });
    check("L484", &enable);
}

#[tokio::test]
async fn migration__command_recorder__test_invert_remove_foreign_key_with_on_delete_on_update() {
    let _cx = Cx::new(&[]).await;
    let enable = inverse(SYM, |s| {
        s.remove_foreign_key("dogs", "person_id", "people", "id")
            .on_delete(OnDelete::SetNull)
            .on_update(OnDelete::Cascade);
    });
    check("L489", &enable);
}

#[tokio::test]
async fn migration__command_recorder__test_invert_remove_foreign_key_with_to_table_in_options() {
    let _cx = Cx::new(&[]).await;
    let enable = inverse(SYM, |s| {
        s.remove_foreign_key("dogs", "person_id", "people", "id");
    });
    check("L494", &enable);
    let rec = Rec {
        column_sym: true,
        ..SYM
    };
    let enable = inverse(rec, |s| {
        s.remove_foreign_key("dogs", "owner_id", "people", "id");
    });
    check("L497", &enable);
}

#[tokio::test]
async fn migration__command_recorder__test_invert_transaction_with_irreversible_inside_is_irreversible(
) {
    let _cx = Cx::new(&[]).await;
    // `transaction { execute .. }`: a migration is already one transaction in
    // loco-orm, so the block is its body.
    let r = mig::check_reversible(|s| s.execute("some sql"));
    check_err("L515", &r);
}

#[tokio::test]
async fn migration__command_recorder__test_invert_add_check_constraint() {
    let _cx = Cx::new(&[]).await;
    let remove = inverse(SYM, |s| s.add_check("dogs", "speed_check", "speed > 0"));
    check("L526", &remove);
}

#[tokio::test]
async fn migration__command_recorder__test_invert_remove_check_constraint() {
    let _cx = Cx::new(&[]).await;
    let add = inverse(SYM, |s| s.remove_check("dogs", "speed_check", "speed > 0"));
    check("L536", &add);
}

#[tokio::test]
async fn migration__command_recorder__test_invert_create_enum() {
    let _cx = Cx::new(&[]).await;
    let drop_enum = inverse(SYM, |s| s.create_enum("color", ["blue", "green"]));
    check("L574", &drop_enum);
}

#[tokio::test]
async fn migration__command_recorder__test_invert_drop_enum() {
    let _cx = Cx::new(&[]).await;
    let create = inverse(SYM, |s| s.drop_enum("color", ["blue", "green"]));
    check("L579", &create);
}

#[tokio::test]
async fn migration__command_recorder__test_invert_add_column() {
    let _cx = Cx::new(&[]).await;
    let rec = Rec {
        empty_opts: true,
        ty: Some("type"),
        ..SYM
    };
    let remove = inverse(rec, |s| {
        s.add_column("table", "column", |c| {
            c.string();
        });
    });
    check("L223", &remove);
}

#[tokio::test]
async fn migration__command_recorder__test_invert_remove_column() {
    let _cx = Cx::new(&[]).await;
    let rec = Rec {
        empty_opts: true,
        ty: Some("type"),
        ..SYM
    };
    let add = inverse(rec, |s| {
        s.remove_column_with("table", "column", |c| {
            c.string();
        });
    });
    check("L294", &add);
}

#[tokio::test]
async fn migration__command_recorder__test_invert_create_join_table() {
    let _cx = Cx::new(&[]).await;
    let drop = inverse(SYM, |s| s.create_join_table("musics", "artists", |_| {}));
    check("L202", &drop);
}

#[tokio::test]
async fn migration__command_recorder__test_invert_create_join_table_with_table_name() {
    let _cx = Cx::new(&[]).await;
    let drop = inverse(SYM, |s| {
        s.join_table("musics", "artists")
            .table_name("catalog")
            .create(|_| {});
    });
    check("L207", &drop);
}

#[tokio::test]
async fn migration__command_recorder__test_invert_drop_join_table() {
    let _cx = Cx::new(&[]).await;
    // `block = Proc.new { }` (line 211) is the table block.
    let rec = Rec {
        block: Some(211),
        ..SYM
    };
    let create = inverse(rec, |s| {
        s.join_table("musics", "artists")
            .table_name("catalog")
            .drop(|_| {});
    });
    check("L213", &create);
}

#[tokio::test]
async fn migration__command_recorder__test_invert_add_timestamps() {
    let _cx = Cx::new(&[]).await;
    let remove = inverse(SYM, |s| s.add_timestamps("table"));
    check("L389", &remove);
}

#[tokio::test]
async fn migration__command_recorder__test_invert_remove_timestamps() {
    let _cx = Cx::new(&[]).await;
    let add = inverse(SYM, |s| {
        s.remove_timestamps_with("table", |c| {
            c.null();
        });
    });
    check("L394", &add);
}

#[tokio::test]
async fn migration__command_recorder__test_invert_add_reference() {
    let _cx = Cx::new(&[]).await;
    // `add_reference :table, :taggable, polymorphic: true` is `add_morph`.
    let remove = inverse(SYM, |s| s.add_morph("table", "taggable", |_| {}));
    check("L399", &remove);
}

#[tokio::test]
async fn migration__command_recorder__test_invert_remove_reference() {
    let _cx = Cx::new(&[]).await;
    let add = inverse(SYM, |s| s.remove_morph("table", "taggable", |_| {}));
    check("L409", &add);
}
