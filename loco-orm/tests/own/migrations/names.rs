//! A name the database would cut short is refused before any statement runs, in every kind of step.
use loco_orm::migrate::prelude::*;
use loco_orm::migrate::ColType;

use super::common::F;

const LONG: &str = "a_name_of_seventy_bytes_which_is_more_than_postgresql_keeps_of_a_name_";

type Call = (&'static str, fn(&mut Schema));

fn refusal(call: fn(&mut Schema)) -> String {
    let one = Migrations::new().add(1, "one", F(call));
    match one.recorded(1, Direction::Up) {
        Ok(_) => String::new(),
        Err(e) => e.to_string(),
    }
}

/// Each call has one name that is too long.
fn refused(calls: &[Call]) {
    let wanted = "is too long (70 characters); the limit is";
    let passed: Vec<_> = calls
        .iter()
        .map(|(name, call)| (name, refusal(*call)))
        .filter(|(_, said)| !(said.contains(LONG) && said.contains(wanted)))
        .collect();
    assert!(passed.is_empty(), "{passed:#?}");
}

#[test]
fn of_tables_and_columns() {
    refused(&[
        ("create_table", |s| {
            s.create_table(LONG, |t| {
                t.id();
            });
        }),
        ("a column", |s| {
            s.create_table("t", |t| {
                t.integer(LONG);
            });
        }),
        ("create_table_as", |s| s.create_table_as(LONG, "SELECT 1")),
        ("drop_table", |s| s.drop_table(LONG)),
        ("create_table force: :cascade", |s| {
            s.create_table_force_cascade(LONG, |t| {
                t.id();
            });
        }),
        ("rename_table from", |s| s.rename_table(LONG, "t")),
        ("rename_table to", |s| s.rename_table("t", LONG)),
        ("add_column", |s| {
            s.add_column("t", LONG, |c| {
                c.integer();
            });
        }),
        ("add_column table", |s| {
            s.add_column(LONG, "a", |c| {
                c.integer();
            });
        }),
        ("change_column", |s| {
            s.change_column("t", LONG, |c| {
                c.integer();
            });
        }),
        ("rename_column table", |s| s.rename_column(LONG, "a", "b")),
        ("rename_column from", |s| s.rename_column("t", LONG, "b")),
        ("rename_column to", |s| s.rename_column("t", "a", LONG)),
        ("remove_column", |s| s.remove_column("t", LONG)),
        ("change_column_default", |s| {
            s.change_column_default_to("t", LONG, 1);
        }),
        ("change_table", |s| s.change_table(LONG, |t| t.remove("a"))),
        ("change_table bulk", |s| {
            s.change_table_bulk(LONG, |t| t.remove("a"));
        }),
        ("a column of change_table bulk", |s| {
            s.change_table_bulk("t", |t| t.remove(LONG));
        }),
        ("create_virtual_table", |s| {
            s.create_virtual_table(LONG, "fts5", ["a"]);
        }),
        ("change_table_comment", |s| {
            s.change_table_comment(LONG, None, Some("a"));
        }),
        ("change_column_comment", |s| {
            s.change_column_comment(LONG, "a", None, Some("a"));
        }),
    ]);
}

#[test]
fn of_indexes_and_constraints() {
    refused(&[
        ("add_index", |s| {
            s.add_index("t", ["a"]).name(LONG);
        }),
        ("rename_index", |s| s.rename_index("t", "a", LONG)),
        ("add_foreign_key", |s| {
            s.add_foreign_key("t", "u").name(LONG);
        }),
        ("add_foreign_key from", |s| {
            s.add_foreign_key(LONG, "u");
        }),
        ("add_foreign_key to", |s| {
            s.add_foreign_key("t", LONG);
        }),
        ("remove_foreign_key", |s| {
            s.remove_foreign_key("t", "u").name(LONG);
        }),
        ("validate_foreign_key", |s| {
            s.validate_foreign_key(LONG, "u");
        }),
        ("add_check_constraint", |s| {
            s.add_check_constraint("t", LONG, "a > 0");
        }),
        ("a check of", |s| s.add_check_constraint(LONG, "c", "a > 0")),
        ("remove_check_constraint", |s| {
            s.remove_check_constraint("t", LONG, "a > 0");
        }),
        ("validate_check_constraint", |s| {
            s.validate_check_constraint("t", LONG);
        }),
        ("validate_constraint", |s| {
            s.validate_constraint(LONG, "c");
        }),
        ("add_unique_constraint", |s| {
            s.add_unique_constraint("t", "a").name(LONG);
        }),
        ("remove_unique_constraint", |s| {
            s.remove_unique_constraint_named("t", LONG);
        }),
        ("remove_unique_constraint of", |s| {
            s.remove_unique_constraint(LONG, "a");
        }),
        ("add_exclusion_constraint", |s| {
            s.add_exclusion_constraint("t", "a WITH =").name(LONG);
        }),
        ("remove_exclusion_constraint", |s| {
            s.remove_exclusion_constraint_named("t", LONG);
        }),
    ]);
}

#[test]
fn of_types_views_extensions_and_schemas() {
    refused(&[
        ("enable_extension", |s| s.enable_extension(LONG)),
        ("disable_extension", |s| s.disable_extension(LONG)),
        ("create_schema", |s| s.create_schema(LONG)),
        ("drop_schema", |s| s.drop_schema(LONG)),
        ("rename_schema from", |s| s.rename_schema(LONG, "s")),
        ("rename_schema to", |s| s.rename_schema("s", LONG)),
        ("create_enum", |s| s.create_enum(LONG, ["a"])),
        ("drop_enum", |s| s.drop_enum(LONG, ["a"])),
        ("rename_enum", |s| s.rename_enum("mood", LONG)),
        ("add_enum_value", |s| {
            s.add_enum_value(LONG, "a");
        }),
        ("rename_enum_value from", |s| {
            s.rename_enum_value("mood", LONG, "b");
        }),
        ("rename_enum_value to", |s| {
            s.rename_enum_value("mood", "a", LONG);
        }),
        ("create_type", |s| {
            s.create_type(LONG, [("x", ColType::Integer)]);
        }),
        ("create_range_type", |s| {
            s.create_range_type(LONG, ColType::Date, None, None);
        }),
        ("create_domain", |s| s.create_domain(LONG, ColType::Text)),
        ("create_view", |s| s.create_view(LONG, "SELECT 1")),
    ]);
}

/// Each part of `"schema".table` is a name of its own; a dot inside the quotes does not end it.
#[test]
fn each_part_of_a_quoted_name_is_measured_alone() {
    let rename = |to: &'static str| -> String {
        REFUSED.set(to);
        refusal(|s| s.rename_table("t", REFUSED.get()))
    };
    let forty = "forty_bytes_are_well_within_what_is_kept";
    let leak = |s: String| -> &'static str { Box::leak(s.into_boxed_str()) };
    assert_eq!(rename(leak(format!("\"{forty}\".\"{forty}\""))), "");
    assert_eq!(rename(leak(format!("\"{forty}\".{forty}"))), "");
    let long = format!("Table name '{LONG}' is too long");
    for name in [
        format!("\"{LONG}\".t"),
        format!("\"s\".\"{LONG}\""),
        format!("s.\"{LONG}\""),
        format!("\"s\".{LONG}"),
    ] {
        let said = rename(leak(name.clone()));
        assert!(said.contains(&long), "{name}: {said}");
    }
}

thread_local! {
    static REFUSED: std::cell::Cell<&'static str> = const { std::cell::Cell::new("") };
}

#[test]
fn a_name_is_not_empty() {
    let said = refusal(|s| s.rename_table("t", ""));
    assert!(said.contains("an empty name"), "{said}");
    let said = refusal(|s| s.create_view("", "SELECT 1"));
    assert!(said.contains("an empty name"), "{said}");
}

/// The logger hides the values of these columns before any model is used.
#[test]
fn of_the_encrypted_columns() {
    let of = |all: Migrations| all.__encrypted_columns(&["email", "notes"]);
    assert!(Migrations::new().__encrypted().is_empty());
    assert_eq!(of(Migrations::new()).__encrypted(), ["email", "notes"]);
}

/// `describe` names a column's type from these, with no database.
#[test]
fn of_the_types_the_columns_end_up_with() {
    let all = Migrations::new()
        .add(
            1,
            "create",
            F(|s| {
                s.create_table("posts", |t| {
                    t.id();
                    t.string("title").limit(200);
                    t.string("gone");
                    t.timestamp("published_at");
                    t.timestamps();
                });
                s.create_table("raw", |t| {
                    t.id();
                });
            }),
        )
        .add(
            2,
            "change",
            F(|s| {
                s.rename_column("posts", "title", "name");
                s.remove_column("posts", "gone");
                s.add_column("posts", "body", |c| {
                    c.text();
                });
            }),
        );
    let types = all.column_types(loco_orm::Dialect::Postgres).unwrap();
    let of = |column: &str| types.get(&("posts".to_owned(), column.to_owned()));
    assert_eq!(of("name"), Some(&ColType::String(Some(200))));
    assert_eq!(of("body"), Some(&ColType::Text));
    assert_eq!(of("published_at"), Some(&ColType::Timestamp));
    assert_eq!(of("created_at"), Some(&ColType::DateTime));
    assert_eq!((of("title"), of("gone")), (None, None));
}
