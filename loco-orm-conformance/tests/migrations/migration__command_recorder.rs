//! `migration/command_recorder_test.rb`.
//!
//! Rails' `CommandRecorder` is loco-orm's `Schema`: a migration body records
//! operations and nothing touches the database (§10.1, D72.3). `record :verb,
//! [args]` is the matching `Schema` call; `revert { … }` is `Schema::revert`;
//! `inverse_of` raising `IrreversibleMigration` is `Migrations::check_reversible`
//! failing with `Error::Irreversible`. Recorded commands are projected with
//! `mig::command` (`"drop_table x"` -> `[:drop_table, [:x], nil]`).
use loco_orm::migrate::{ColumnType, OnDelete, RecordedOp, Schema};
use loco_orm_conformance::mig::{self, Mig};
use loco_orm_conformance::mig_rec::{reverted_ops, Rec};
use loco_orm_conformance::oracle::unchecked;
use loco_orm_conformance::oracle::Dialect as OracleDialect;
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn migration__command_recorder__test_irreversible_commands_raise_exception() {
    let mut m = Mig::new().await;
    // `@recorder.revert { @recorder.execute "some sql" }`: loco-orm refuses the migration that
    // records it, before a statement runs.
    let r = m.apply(|s| s.revert(|s| s.execute("some sql"))).await;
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
    // `match:`: the message says what would make it reversible.
    let text = r.err().map_or_else(String::new, |e| e.to_string());
    check_held(
        "L175#0",
        &["assert_raises"],
        text.contains("drop_table is only reversible if given"),
    );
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
async fn migration__command_recorder__test_invert_rename_index() {
    let _cx = Cx::new(&[]).await;
    let rename = inverse(SYM, |s| s.rename_index("table", "old", "new"));
    check("L384", &rename);
}

#[tokio::test]
async fn migration__command_recorder__test_invert_rename_enum() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let enum_ = inverse(SYM, |s| s.rename_enum("dog_breed", "breed"));
    check("L594", &enum_);
}

#[tokio::test]
async fn migration__command_recorder__test_invert_rename_enum_with_to_option() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    // `rename_enum :dog_breed, to: :breed`: `to:` is the second positional name here, so
    // the call is the same one; the inverse is read from the reverted list.
    let ops = reverted_ops(|s| s.rename_enum("dog_breed", "breed"));
    let enum_ = ops.first().map(|op| SYM.cmd(op));
    check("L599", &enum_);
}

#[tokio::test]
async fn migration__command_recorder__test_invert_rename_enum_value() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let enum_value = inverse(SYM, |s| {
        s.rename_enum_value("dog_breed", "retriever", "beagle");
    });
    check("L610", &enum_value);
}

#[tokio::test]
async fn migration__command_recorder__test_invert_enable_extension() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let disable = inverse(SYM, |s| s.enable_extension("uuid-ossp"));
    check("L424", &disable);
}

#[tokio::test]
async fn migration__command_recorder__test_invert_disable_extension() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let enable = inverse(SYM, |s| s.disable_extension("uuid-ossp"));
    check("L429", &enable);
}

#[tokio::test]
async fn migration__command_recorder__test_invert_create_schema() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let disable = inverse(SYM, |s| s.create_schema("myschema"));
    check("L434", &disable);
}

#[tokio::test]
async fn migration__command_recorder__test_invert_drop_schema() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let enable = inverse(SYM, |s| s.drop_schema("myschema"));
    check("L439", &enable);
}

#[tokio::test]
async fn migration__command_recorder__test_invert_create_virtual_table() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let drop = inverse(SYM, |s| {
        s.create_virtual_table(
            "searchables",
            "fts5",
            ["content", "meta UNINDEXED", "tokenize='porter ascii'"],
        );
    });
    check("L627", &drop);
}

#[tokio::test]
async fn migration__command_recorder__test_invert_drop_virtual_table() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let create = inverse(SYM, |s| {
        s.drop_virtual_table_with("searchables", "fts5", ["title", "content"]);
    });
    check("L632", &create);
}

#[tokio::test]
async fn migration__command_recorder__test_invert_drop_virtual_table_without_options() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let r = mig::check_reversible(|s| s.drop_virtual_table("searchables"));
    check_err("L636", &r);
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

/// [`inverse`] of a column given Rails' placeholder type `:type`: the port gives `string()`, and
/// `:type` is written only for an inverse that still has that type.
fn inverse_of_type(rec: Rec, f: impl FnOnce(&mut Schema)) -> Option<serde_json::Value> {
    let ops = reverted_ops(f);
    let op = ops.first()?;
    let column = match op {
        RecordedOp::AddColumn { column, .. } => Some(column),
        RecordedOp::RemoveColumn { column, .. } => column.as_ref(),
        _ => None,
    };
    let kept = column.is_some_and(|c| c.ty == ColumnType::Varchar(None));
    let ty = kept.then_some("type");
    Some(Rec { ty, ..rec }.cmd(op))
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
    let mut m = Mig::new().await;
    let ops = reverted_ops(|s| {
        s.change_table("fruits", |t| {
            t.string("name");
            t.rename("kind", "cultivar");
        });
    });
    let commands: Vec<_> = ops.iter().map(|op| SYM.cmd(op)).collect();
    check("L102", &commands);
    let r = m
        .apply(|s| s.revert(|s| s.change_table("fruits", |t| t.remove("kind"))))
        .await;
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
        s.change_column_default("table", "column", "old_value", "new_value");
    });
    check("L245", &change);
}

#[tokio::test]
async fn migration__command_recorder__test_invert_change_column_default_with_from_and_to_with_boolean(
) {
    let _cx = Cx::new(&[]).await;
    let change = inverse(SYM, |s| {
        s.change_column_default("table", "column", true, false);
    });
    check("L250", &change);
}

#[tokio::test]
async fn migration__command_recorder__test_invert_change_column_null() {
    let _cx = Cx::new(&[]).await;
    let add = inverse(SYM, |s| {
        s.change_column_null("table", "column", true);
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
    // `inverse_of :remove_column, [:table, :column, { null: false }]`: an option and no type.
    let r = mig::check_reversible(|s| {
        s.remove_column_with("table", "column", |c| {
            c.not_null();
        });
    });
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

/// `remove_index :table, [:one, :two], options: true`. `options` is an option Rails made up for the
/// test, to see any option kept; there is no such option to give here, so `unique` stands for it and
/// is renamed in the recorded command.
fn inverse_of_remove_index_with_an_option() -> Option<serde_json::Value> {
    let mut add = inverse(SYM, |s| {
        s.remove_index("table", ["one", "two"]).unique();
    })?;
    let options = add.pointer_mut("/1/2")?.as_object_mut()?;
    let kept = options.remove(":unique")?;
    options.insert(":options".to_owned(), kept);
    Some(add)
}

#[tokio::test]
async fn migration__command_recorder__test_invert_remove_index_with_positional_column() {
    let _cx = Cx::new(&[]).await;
    check("L358", &inverse_of_remove_index_with_an_option());
}

/// `column: [:one, :two]` is the same call as the positional columns here.
#[tokio::test]
async fn migration__command_recorder__test_invert_remove_index_with_column() {
    let _cx = Cx::new(&[]).await;
    check("L363", &inverse_of_remove_index_with_an_option());
}

#[tokio::test]
async fn migration__command_recorder__test_invert_add_belongs_to_alias() {
    let _cx = Cx::new(&[]).await;
    // `add_belongs_to :table, :user` is `add_reference`, and Rails adds no key.
    let remove = inverse(SYM, |s| {
        s.add_reference("table", "user_id", "users")
            .foreign_key(true)
            .foreign_key(false);
    });
    check("L404", &remove);
}

#[tokio::test]
async fn migration__command_recorder__test_invert_remove_belongs_to_alias() {
    let _cx = Cx::new(&[]).await;
    let add = inverse(SYM, |s| {
        s.remove_reference("table", "user_id", "users")
            .foreign_key(true)
            .foreign_key(false);
    });
    check("L419", &add);
}

#[tokio::test]
async fn migration__command_recorder__test_invert_remove_reference_with_index_and_foreign_key() {
    let _cx = Cx::new(&[]).await;
    let add = inverse(SYM, |s| {
        s.remove_reference("table", "taggable_id", "taggables")
            .foreign_key(true);
    });
    check("L414", &add);
}

#[tokio::test]
async fn migration__command_recorder__test_invert_add_foreign_key() {
    let _cx = Cx::new(&[]).await;
    let enable = inverse(SYM, |s| {
        s.add_foreign_key("dogs", "people");
    });
    check("L444", &enable);
}

#[tokio::test]
async fn migration__command_recorder__test_invert_remove_foreign_key() {
    let _cx = Cx::new(&[]).await;
    let enable = inverse(SYM, |s| {
        s.remove_foreign_key("dogs", "people");
    });
    check("L449", &enable);
}

#[tokio::test]
async fn migration__command_recorder__test_invert_add_foreign_key_with_column() {
    let _cx = Cx::new(&[]).await;
    let enable = inverse(SYM, |s| {
        s.add_foreign_key("dogs", "people").column("owner_id");
    });
    check("L454", &enable);
}

#[tokio::test]
async fn migration__command_recorder__test_invert_remove_foreign_key_with_column() {
    let _cx = Cx::new(&[]).await;
    let enable = inverse(SYM, |s| {
        s.remove_foreign_key("dogs", "people").column("owner_id");
    });
    check("L459", &enable);
}

#[tokio::test]
async fn migration__command_recorder__test_invert_add_foreign_key_with_column_and_name() {
    let _cx = Cx::new(&[]).await;
    let enable = inverse(SYM, |s| {
        s.add_foreign_key("dogs", "people")
            .column("owner_id")
            .name("fk");
    });
    check("L469", &enable);
}

#[tokio::test]
async fn migration__command_recorder__test_invert_remove_foreign_key_with_column_and_name() {
    let _cx = Cx::new(&[]).await;
    let enable = inverse(SYM, |s| {
        s.remove_foreign_key("dogs", "people")
            .column("owner_id")
            .name("fk");
    });
    check("L474", &enable);
}

#[tokio::test]
async fn migration__command_recorder__test_invert_remove_foreign_key_with_primary_key() {
    let _cx = Cx::new(&[]).await;
    let enable = inverse(SYM, |s| {
        s.remove_foreign_key("dogs", "people")
            .primary_key("person_id");
    });
    check("L479", &enable);
}

#[tokio::test]
async fn migration__command_recorder__test_invert_remove_foreign_key_with_primary_key_and_to_table_in_options(
) {
    let _cx = Cx::new(&[]).await;
    let enable = inverse(SYM, |s| {
        s.remove_foreign_key("dogs", "people").primary_key("uuid");
    });
    check("L484", &enable);
}

#[tokio::test]
async fn migration__command_recorder__test_invert_remove_foreign_key_with_on_delete_on_update() {
    let _cx = Cx::new(&[]).await;
    let enable = inverse(SYM, |s| {
        s.remove_foreign_key("dogs", "people")
            .on_delete(OnDelete::SetNull)
            .on_update(OnDelete::Cascade);
    });
    check("L489", &enable);
}

#[tokio::test]
async fn migration__command_recorder__test_invert_remove_foreign_key_with_to_table_in_options() {
    let _cx = Cx::new(&[]).await;
    let enable = inverse(SYM, |s| {
        s.remove_foreign_key("dogs", "people");
    });
    check("L494", &enable);
    let rec = Rec {
        column_sym: true,
        ..SYM
    };
    let enable = inverse(rec, |s| {
        s.remove_foreign_key("dogs", "people").column("owner_id");
    });
    check("L497", &enable);
}

#[tokio::test]
async fn migration__command_recorder__test_invert_transaction_with_irreversible_inside_is_irreversible(
) {
    let mut m = Mig::new().await;
    let r = m
        .apply(|s| s.revert(|s| s.transaction(|s| s.execute("some sql"))))
        .await;
    check_err("L515", &r);
}

#[tokio::test]
async fn migration__command_recorder__test_invert_add_check_constraint() {
    let _cx = Cx::new(&[]).await;
    let remove = inverse(SYM, |s| {
        s.add_check_constraint("dogs", "speed_check", "speed > 0");
    });
    check("L526", &remove);
}

#[tokio::test]
async fn migration__command_recorder__test_invert_remove_check_constraint() {
    let _cx = Cx::new(&[]).await;
    let add = inverse(SYM, |s| {
        s.remove_check_constraint("dogs", "speed_check", "speed > 0");
    });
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
        ..SYM
    };
    let remove = inverse_of_type(rec, |s| {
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
        ..SYM
    };
    let add = inverse_of_type(rec, |s| {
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

// ---- `if_exists` / `if_not_exists` inversions (D229) ------------------------------------

#[tokio::test]
async fn migration__command_recorder__test_invert_create_table_with_if_not_exists() {
    let _cx = Cx::new(&[]).await;
    let rec = Rec {
        empty_opts: true,
        ..SYM
    };
    // `@recorder.revert { record :create_table, [:system_settings, if_not_exists: true] }`
    let drop_table = inverse(rec, |s| {
        s.create_table_if_not_exists("system_settings", |t| {
            t.id();
        });
    });
    check("L153", &drop_table);
}

#[tokio::test]
async fn migration__command_recorder__test_invert_drop_table_with_if_exists() {
    let _cx = Cx::new(&[]).await;
    let rec = Rec {
        block: Some(169),
        empty_blocks: true,
        ..SYM
    };
    let create_table = inverse(rec, |s| {
        s.drop_table_with_if_exists("people_reminders", |_| {});
    });
    check("L171", &create_table);
}

#[tokio::test]
async fn migration__command_recorder__test_invert_add_column_if_not_exists() {
    let _cx = Cx::new(&[]).await;
    let remove = inverse_of_type(SYM, |s| {
        s.add_column_if_not_exists("table", "column", |c| {
            c.string();
        });
    });
    check("L228", &remove);
}

#[tokio::test]
async fn migration__command_recorder__test_invert_remove_foreign_key_if_exists() {
    let _cx = Cx::new(&[]).await;
    let enable = inverse(SYM, |s| {
        s.remove_foreign_key("dogs", "people").if_exists();
    });
    check("L464", &enable);
}

#[tokio::test]
async fn migration__command_recorder__test_invert_add_check_constraint_if_not_exists() {
    let _cx = Cx::new(&[]).await;
    let enable = inverse(SYM, |s| {
        s.add_check_constraint_if_not_exists("dogs", "speed_check", "speed > 0");
    });
    check("L531", &enable);
}

#[tokio::test]
async fn migration__command_recorder__test_invert_remove_check_constraint_if_exists() {
    let _cx = Cx::new(&[]).await;
    let enable = inverse(SYM, |s| {
        s.remove_check_constraint_if_exists("dogs", "speed_check", "speed > 0");
    });
    check("L547", &enable);
}

// ---- unique constraints (D229) ----------------------------------------------------------

#[tokio::test]
async fn migration__command_recorder__test_invert_add_unique_constraint_constraint_with_using_index(
) {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    // `inverse_of :add_unique_constraint, [:dogs, using_index: "unique_index"]`: promoting
    // an index to a constraint does not give the index back.
    let r = mig::check_reversible(|s| {
        s.add_unique_constraint_using_index("dogs", "unique_index");
    });
    check_err("L551", &r);
}

#[tokio::test]
async fn migration__command_recorder__test_invert_remove_unique_constraint_constraint() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let enable = inverse(SYM, |s| {
        s.remove_unique_constraint("dogs", ["speed"])
            .deferrable()
            .name("uniq_speed");
    });
    check("L558", &enable);
}

#[tokio::test]
async fn migration__command_recorder__test_invert_remove_unique_constraint_constraint_without_options(
) {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let enable = inverse(SYM, |s| {
        s.remove_unique_constraint("dogs", ["speed"]);
    });
    check("L563", &enable);
}

#[tokio::test]
async fn migration__command_recorder__test_invert_remove_unique_constraint_constraint_without_columns(
) {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    // `inverse_of :remove_unique_constraint, [:dogs, name: "uniq_speed"]`: no columns,
    // nothing to add back.
    let r = mig::check_reversible(|s| s.remove_unique_constraint_named("dogs", "uniq_speed"));
    check_err("L567", &r);
}

// ---- comments (D229, PostgreSQL) --------------------------------------------------------

#[tokio::test]
async fn migration__command_recorder__test_invert_change_column_comment_with_from_and_to() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let change = inverse(SYM, |s| {
        s.change_column_comment("table", "column", Some("old_value"), Some("new_value"));
    });
    check("L262", &change);
}

#[tokio::test]
async fn migration__command_recorder__test_invert_change_column_comment_with_from_and_to_with_nil()
{
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let change = inverse(SYM, |s| {
        s.change_column_comment("table", "column", None, Some("new_value"));
    });
    check("L267", &change);
}

#[tokio::test]
async fn migration__command_recorder__test_invert_change_table_comment_with_from_and_to() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let change = inverse(SYM, |s| {
        s.change_table_comment("table", Some("old_value"), Some("new_value"));
    });
    check("L278", &change);
}

#[tokio::test]
async fn migration__command_recorder__test_invert_change_table_comment_with_from_and_to_with_nil() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let change = inverse(SYM, |s| {
        s.change_table_comment("table", None, Some("new_value"));
    });
    check("L283", &change);
}

// ---- `change_table(.., bulk: true)` (D229) ----------------------------------------------

/// The block of `test_bulk_invert_change_table`.
fn fruits(t: &mut loco_orm::migrate::TableBuilder) {
    t.string("name");
    t.rename("kind", "cultivar");
}

#[tokio::test]
async fn migration__command_recorder__test_bulk_invert_change_table() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    // `@recorder.revert { change_table :fruits, bulk: true, &block }`, and the same
    // reverted twice: each is the one `change_table` command, not the block's calls.
    let once = reverted_ops(|s| s.change_table_bulk("fruits", fruits));
    let twice = reverted_ops(|s| s.revert(|s| s.change_table_bulk("fruits", fruits)));
    let commands: Vec<serde_json::Value> = once
        .iter()
        .chain(twice.iter())
        .map(|op| {
            // `command[0...-1]`: the block is not compared.
            let serde_json::Value::Array(mut parts) = SYM.cmd(op) else {
                panic!("a command is a list");
            };
            parts.truncate(2);
            serde_json::Value::Array(parts)
        })
        .collect();
    check("L133", &commands);
}

#[tokio::test]
async fn migration__command_recorder__test_inverse_of_raise_exception_on_unknown_commands() {
    let _cx = Cx::new(&[]).await;
    // `@recorder.inverse_of :execute, ["some sql"]`: a raw statement has no inverse.
    let r = mig::check_reversible(|s| s.execute("some sql"));
    check_err("L46", &r);
}

#[tokio::test]
async fn migration__command_recorder__test_send_delegates_to_record() {
    let _cx = Cx::new(&[]).await;
    unchecked(
        "L30",
        &["assert_respond_to"],
        "`create_table` is a method of `Schema`: a call to a missing one does not compile",
    );
    // `recorder.send(:create_table, :horses)`.
    let mut s = Schema::new();
    s.create_table("horses", |t| {
        t.id();
    });
    let commands: Vec<_> = s.operations().iter().map(|o| mig::command(o)).collect();
    check("L32", &commands);
}

// `drop_table :musics, :artists`: here `drop_tables_if_exists`, the only way to name several
// tables. It has no definitions, so it has no inverse either.

#[tokio::test]
async fn migration__command_recorder__test_invert_drop_table_with_multiple_tables() {
    let _cx = Cx::new(&[]).await;
    let r = mig::check_reversible(|s| s.drop_tables_if_exists(["musics", "artists"]));
    check_err("L181", &r);
    let text = r.err().map_or_else(String::new, |e| e.to_string());
    check_held(
        "L181#0",
        &["assert_raises"],
        text.contains("drop_table is only reversible if given"),
    );
}

#[tokio::test]
async fn migration__command_recorder__test_invert_drop_table_with_multiple_tables_and_options() {
    let _cx = Cx::new(&[]).await;
    // `id: false` is left out: it describes one table, which `drop_table_with` takes. A drop of several
    // has only `if_exists`.
    let r = mig::check_reversible(|s| s.drop_tables_if_exists(["musics", "artists"]));
    check_err("L187", &r);
    let text = r.err().map_or_else(String::new, |e| e.to_string());
    check_held(
        "L187#0",
        &["assert_raises"],
        text.contains("drop_table is only reversible if given"),
    );
}

#[tokio::test]
async fn migration__command_recorder__test_invert_change_column_default() {
    let _cx = Cx::new(&[]).await;
    let r = mig::check_reversible(|s| {
        s.change_column_default_to("table", "column", "default_value");
    });
    check_err("L238", &r);
}

#[tokio::test]
async fn migration__command_recorder__test_invert_drop_virtual_table_without_values() {
    // SQLite only.
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    // `:fts5` is left out: the module without its values does not compile, `drop_virtual_table_with`
    // takes both and `drop_virtual_table` neither.
    let r = mig::check_reversible(|s| s.drop_virtual_table("searchables"));
    check_err("L642", &r);
}

#[tokio::test]
async fn migration__command_recorder__test_invert_remove_index_with_no_column() {
    let _cx = Cx::new(&[]).await;
    // `inverse_of :remove_index, [:table, name: "new_index"]`: the index is known by its name alone.
    let r = mig::check_reversible(|s| {
        s.remove_index_named("table", "new_index");
    });
    check_err("L377", &r);
}

#[tokio::test]
async fn migration__command_recorder__test_invert_remove_foreign_key_is_irreversible_without_to_table(
) {
    let _cx = Cx::new(&[]).await;
    let by_column = mig::check_reversible(|s| {
        s.remove_foreign_key_on("dogs", "owner_id");
    });
    check_err("L501", &by_column);
    let by_name = mig::check_reversible(|s| {
        s.remove_foreign_key_named("dogs", "fk");
    });
    check_err("L505", &by_name);
    unchecked(
        "L509",
        &["assert_raises"],
        "`remove_foreign_key :dogs` says neither which key nor to which table: no call takes the table alone",
    );
}
