//! The SQL each schema call of a migration sends, forwards and backwards.
use loco_orm::migrate::prelude::*;
use loco_orm::migrate::{ColType, Compat, RecordedOp};
use loco_orm::Dialect;

use super::common::{sqlite, F};
use super::support::alone;

type Call = fn(&mut Schema);

/// What the migration would run on PostgreSQL. An error is its message.
async fn plan(call: Call, way: Direction) -> Vec<String> {
    let db = sqlite().await;
    let one = Migrations::new().add(1, "one", F(call));
    match Migrator::new(&db, one).plan(way, Dialect::Postgres) {
        Ok(lines) => lines[1..].to_vec(),
        Err(e) => vec![e.to_string()],
    }
}

/// `call` runs `up`, and `down` when it is rolled back. A line wanted with `…` at its end is a prefix.
async fn runs(call: Call, up: &[&str], down: &[&str]) {
    for (way, wanted) in [(Direction::Up, up), (Direction::Down, down)] {
        let made = plan(call, way).await;
        let same = made.len() == wanted.len()
            && made.iter().zip(wanted).all(|(m, w)| {
                w.strip_suffix('…')
                    .map_or(m == w, |start| m.starts_with(start))
            });
        assert!(same, "{way:?}: {made:#?}\nwanted {wanted:#?}");
    }
}

/// `remove_columns`, `change_column_default` and `remove_timestamps`: the way back needs what was there.
#[tokio::test]
async fn columns_are_removed_together_and_brought_back() {
    runs(
        |s| s.remove_columns("books", ["a", "b"]),
        &[r#"ALTER TABLE "books" DROP COLUMN "a", DROP COLUMN "b""#],
        &["migration 1 cannot be reversed: remove_columns books.a, b (remove_columns is only reversible if given a type: use remove_columns_with)"],
    )
    .await;
    runs(|s| s.remove_columns("books", [] as [&str; 0]), &["configuration: migration 1 one: remove_columns books: you must specify at least one column name"], &["configuration: migration 1 one: remove_columns books: you must specify at least one column name"]).await;
    runs(
        |s| {
            s.remove_columns_with("books", ["a", "b"], |c| {
                c.string().index();
            })
        },
        &[
            r#"DROP INDEX "index_books_on_a""#,
            r#"ALTER TABLE "books" DROP COLUMN "a""#,
            r#"DROP INDEX "index_books_on_b""#,
            r#"ALTER TABLE "books" DROP COLUMN "b""#,
        ],
        &[
            r#"ALTER TABLE "books" ADD COLUMN "a" varchar NOT NULL"#,
            r#"CREATE INDEX "index_books_on_a" ON "books" ("a")"#,
            r#"ALTER TABLE "books" ADD COLUMN "b" varchar NOT NULL"#,
            r#"CREATE INDEX "index_books_on_b" ON "books" ("b")"#,
        ],
    )
    .await;
    runs(
        |s| s.change_column_default_to("books", "a", 5),
        &[r#"ALTER TABLE "books" ALTER COLUMN "a" SET DEFAULT 5"#],
        &["migration 1 cannot be reversed: change_column_default books.a (change_column_default is only reversible if given the value before it: use change_column_default, not change_column_default_to)"],
    )
    .await;
    runs(
        |s| {
            s.change_table("books", |t| {
                t.remove_timestamps();
            })
        },
        &[
            r#"ALTER TABLE "books" DROP COLUMN "updated_at""#,
            r#"ALTER TABLE "books" DROP COLUMN "created_at""#,
        ],
        &[
            r#"ALTER TABLE "books" ADD COLUMN "created_at" timestamp(6) NOT NULL"#,
            r#"ALTER TABLE "books" ADD COLUMN "updated_at" timestamp(6) NOT NULL"#,
        ],
    )
    .await;
}

/// `change_table_comment` and `change_column_comment` with `from:` and `to:`.
#[tokio::test]
async fn a_comment_goes_back_to_the_old_one() {
    runs(
        |s| s.change_table_comment("books", None, Some("all")),
        &[r#"COMMENT ON TABLE "books" IS 'all'"#],
        &[r#"COMMENT ON TABLE "books" IS NULL"#],
    )
    .await;
    runs(
        |s| s.change_column_comment("books", "a", Some("old"), Some("new")),
        &[r#"COMMENT ON COLUMN "books"."a" IS 'new'"#],
        &[r#"COMMENT ON COLUMN "books"."a" IS 'old'"#],
    )
    .await;
}

/// The constraint stays, so the way back sends nothing.
#[tokio::test]
async fn validating_a_constraint_has_nothing_to_undo() {
    runs(
        |s| s.validate_foreign_key_named("books", "fk"),
        &[r#"ALTER TABLE "books" VALIDATE CONSTRAINT "fk""#],
        &[],
    )
    .await;
    runs(
        |s| s.validate_constraint("books", "cc"),
        &[r#"ALTER TABLE "books" VALIDATE CONSTRAINT "cc""#],
        &[],
    )
    .await;
    runs(
        |s| s.validate_check_constraint("books", "cc"),
        &[r#"ALTER TABLE "books" VALIDATE CONSTRAINT "cc""#],
        &[],
    )
    .await;
    runs(
        |s| {
            s.change_table("books", |t| {
                t.check_constraint_not_valid("c1", "a > 0");
                t.validate_check_constraint("c1");
                t.validate_constraint("c2");
                t.change_default_to("a", 5);
            })
        },
        &[
            r#"ALTER TABLE "books" ADD CONSTRAINT "c1" CHECK (a > 0) NOT VALID"#,
            r#"ALTER TABLE "books" VALIDATE CONSTRAINT "c1""#,
            r#"ALTER TABLE "books" VALIDATE CONSTRAINT "c2""#,
            r#"ALTER TABLE "books" ALTER COLUMN "a" SET DEFAULT 5"#,
        ],
        &["migration 1 cannot be reversed: change_column_default books.a (change_column_default is only reversible if given the value before it: use change_column_default, not change_column_default_to)"],
    )
    .await;
}

/// `add_check_constraint`, with a name made from the table and the expression when none is given.
#[tokio::test]
async fn a_check_constraint_may_skip_the_rows_that_are_there() {
    runs(
        |s| s.add_check_constraint("books", "", "a > 0"),
        &[r#"ALTER TABLE "books" ADD CONSTRAINT "chk_rails_cde036d7de" CHECK (a > 0)"#],
        &[r#"ALTER TABLE "books" DROP CONSTRAINT "chk_rails_cde036d7de""#],
    )
    .await;
    runs(
        |s| s.add_check_constraint_not_valid("books", "cc", "a > 0"),
        &[r#"ALTER TABLE "books" ADD CONSTRAINT "cc" CHECK (a > 0) NOT VALID"#],
        &[r#"ALTER TABLE "books" DROP CONSTRAINT "cc""#],
    )
    .await;
    runs(
        |s| {
            s.change_table("books", |t| {
                t.check_constraint_not_valid("c1", "a > 0");
            })
        },
        &[r#"ALTER TABLE "books" ADD CONSTRAINT "c1" CHECK (a > 0) NOT VALID"#],
        &[r#"ALTER TABLE "books" DROP CONSTRAINT "c1""#],
    )
    .await;
}

/// Composite, range and enum types, and domains.
#[tokio::test]
async fn a_type_is_made_and_dropped_both_ways() {
    runs(
        |s| s.create_type("point3", [("x", ColType::Integer), ("y", ColType::Text)]),
        &[r#"CREATE TYPE "point3" AS ("x" integer, "y" text)"#],
        &[r#"DROP TYPE "point3""#],
    )
    .await;
    runs(
        |s| s.drop_type("point3", [("x", ColType::Integer)]),
        &[r#"DROP TYPE "point3""#],
        &[r#"CREATE TYPE "point3" AS ("x" integer)"#],
    )
    .await;
    runs(
        |s| s.create_range_type("days", ColType::Date, Some("daydiff"), None),
        &[r#"CREATE TYPE "days" AS RANGE (subtype = date, subtype_diff = daydiff)"#],
        &[r#"DROP TYPE "days""#],
    )
    .await;
    runs(
        |s| s.drop_range_type("days", ColType::Date, None, Some("C")),
        &[r#"DROP TYPE "days""#],
        &[r#"CREATE TYPE "days" AS RANGE (subtype = date, collation = "C")"#],
    )
    .await;
    runs(
        |s| s.drop_enum_if_exists("mood", ["a", "b"]),
        &[r#"DROP TYPE IF EXISTS "mood""#],
        &["-- enum mood: only if this migration did it", "DO $$…"],
    )
    .await;
    runs(
        |s| s.create_domain("code", ColType::Text),
        &[r#"CREATE DOMAIN "code" AS text"#],
        &[r#"DROP DOMAIN "code""#],
    )
    .await;
    runs(
        |s| s.drop_domain("code", ColType::Text),
        &[r#"DROP DOMAIN "code""#],
        &[r#"CREATE DOMAIN "code" AS text"#],
    )
    .await;
}

/// `disable_extension`, `create_schema` and `drop_schema` with their options.
#[tokio::test]
async fn extensions_and_schemas_go_both_ways() {
    runs(
        |s| s.disable_extension("hstore"),
        &[r#"DROP EXTENSION IF EXISTS "hstore""#],
        &[r#"CREATE EXTENSION IF NOT EXISTS "hstore""#],
    )
    .await;
    runs(
        |s| s.disable_extension_cascade("hstore"),
        &[r#"DROP EXTENSION IF EXISTS "hstore" CASCADE"#],
        &[r#"CREATE EXTENSION IF NOT EXISTS "hstore""#],
    )
    .await;
    runs(
        |s| s.create_schema("s1"),
        &[r#"CREATE SCHEMA "s1""#],
        &[r#"DROP SCHEMA "s1" CASCADE"#],
    )
    .await;
    runs(
        |s| s.create_schema_if_not_exists("s1"),
        &[r#"CREATE SCHEMA IF NOT EXISTS "s1""#],
        &[
            "-- schema s1: only if this migration did it",
            r#"DROP SCHEMA IF EXISTS "s1" CASCADE"#,
        ],
    )
    .await;
    runs(
        |s| s.create_schema_force("s1"),
        &[
            r#"DROP SCHEMA IF EXISTS "s1" CASCADE"#,
            r#"CREATE SCHEMA "s1""#,
        ],
        &[r#"DROP SCHEMA "s1" CASCADE"#],
    )
    .await;
    runs(
        |s| s.create_schema_with("s1", true, false),
        &[
            r#"DROP SCHEMA IF EXISTS "s1" CASCADE"#,
            r#"CREATE SCHEMA "s1""#,
        ],
        &[r#"DROP SCHEMA "s1" CASCADE"#],
    )
    .await;
    runs(|s| s.create_schema_with("s1", true, true), &["configuration: migration 1 one: options `force` and `if_not_exists` cannot be used simultaneously"], &["configuration: migration 1 one: options `force` and `if_not_exists` cannot be used simultaneously"]).await;
    runs(
        |s| s.drop_schema_if_exists("s1"),
        &[r#"DROP SCHEMA IF EXISTS "s1" CASCADE"#],
        &[
            "-- schema s1: only if this migration did it",
            r#"CREATE SCHEMA IF NOT EXISTS "s1""#,
        ],
    )
    .await;
}

#[tokio::test]
async fn a_view_is_dropped_and_made_again() {
    runs(
        |s| s.create_view("v", "SELECT 1"),
        &[r#"CREATE VIEW "v" AS SELECT 1"#],
        &[r#"DROP VIEW "v""#],
    )
    .await;
    runs(
        |s| s.drop_view("v", "SELECT 1"),
        &[r#"DROP VIEW "v""#],
        &[r#"CREATE VIEW "v" AS SELECT 1"#],
    )
    .await;
}

/// `create_table(force: true)` and `force: :cascade`.
#[tokio::test]
async fn a_forced_table_drops_the_old_one_first() {
    runs(
        |s| {
            s.create_table_force("books", |t| {
                t.id();
            })
        },
        &[
            r#"DROP TABLE IF EXISTS "books""#,
            r#"CREATE TABLE "books" ( "id" bigserial PRIMARY KEY )"#,
        ],
        &[r#"DROP TABLE "books""#],
    )
    .await;
    runs(
        |s| {
            s.create_table_force_cascade("books", |t| {
                t.id();
            })
        },
        &[
            r#"DROP TABLE IF EXISTS "books" CASCADE"#,
            r#"CREATE TABLE "books" ( "id" bigserial PRIMARY KEY )"#,
        ],
        &[r#"DROP TABLE "books""#],
    )
    .await;
    runs(
        |s| {
            s.create_table("books", |t| {
                t.uuid_id();
                t.char("a", 3).limit(7);
                t.comment("all the books");
            })
        },
        &[
            r#"CREATE TABLE "books" ( "id" uuid NOT NULL PRIMARY KEY, "a" char(7) NOT NULL )"#,
            r#"COMMENT ON TABLE "books" IS 'all the books'"#,
        ],
        &[r#"DROP TABLE "books""#],
    )
    .await;
}

/// `add_enum_value` with `before:` or `after:`, not both.
#[tokio::test]
async fn an_enum_value_has_one_place() {
    runs(
        |s| {
            s.add_enum_value_with("mood", "x", |v| {
                v.before("y").if_not_exists();
            })
        },
        &[r#"ALTER TYPE "mood" ADD VALUE IF NOT EXISTS 'x' BEFORE 'y'"#],
        &["migration 1 cannot be reversed: add_enum_value mood.x"],
    )
    .await;
    runs(
        |s| {
            s.add_enum_value_with("mood", "x", |v| {
                v.after("y");
            })
        },
        &[r#"ALTER TYPE "mood" ADD VALUE 'x' AFTER 'y'"#],
        &["migration 1 cannot be reversed: add_enum_value mood.x"],
    )
    .await;
    runs(
        |s| {
            s.add_enum_value_with("mood", "x", |v| {
                v.after("y").before("z");
            })
        },
        &["configuration: migration 1 one: Cannot have both :before and :after at the same time"],
        &["configuration: migration 1 one: Cannot have both :before and :after at the same time"],
    )
    .await;
}

#[tokio::test]
async fn the_columns_of_an_index_come_in_any_list() {
    runs(
        |s| {
            s.add_index("books", String::from("a"));
        },
        &[r#"CREATE INDEX "index_books_on_a" ON "books" ("a")"#],
        &[r#"DROP INDEX "index_books_on_a""#],
    )
    .await;
    runs(
        |s| {
            s.add_index("books", &["a", "b"][..]);
        },
        &[r#"CREATE INDEX "index_books_on_a_and_b" ON "books" ("a", "b")"#],
        &[r#"DROP INDEX "index_books_on_a_and_b""#],
    )
    .await;
    runs(
        |s| {
            s.add_index("books", vec!["a", "b"]);
        },
        &[r#"CREATE INDEX "index_books_on_a_and_b" ON "books" ("a", "b")"#],
        &[r#"DROP INDEX "index_books_on_a_and_b""#],
    )
    .await;
}

#[tokio::test]
async fn the_last_option_given_for_an_index_column_counts() {
    runs(
        |s| {
            s.add_index("books", ["a", "b"])
                .order("a", "ASC")
                .order("b", "DESC")
                .order("a", "DESC");
        },
        &[r#"CREATE INDEX "index_books_on_a_and_b" ON "books" ("a" DESC, "b" DESC)"#],
        &[r#"DROP INDEX "index_books_on_a_and_b""#],
    )
    .await;
    runs(
        |s| {
            s.add_index("books", ["a", "b"])
                .opclass("a", "x_ops")
                .opclass("b", "y_ops")
                .opclass("a", "z_ops");
        },
        &[r#"CREATE INDEX "index_books_on_a_and_b" ON "books" ("a" z_ops, "b" y_ops)"#],
        &[r#"DROP INDEX "index_books_on_a_and_b""#],
    )
    .await;
}

/// Without a name it gets the one Rails makes; removed by name alone it cannot be brought back.
#[tokio::test]
async fn a_unique_constraint_goes_both_ways() {
    runs(
        |s| {
            s.add_unique_constraint("books", ["a", "b"]);
        },
        &[r#"ALTER TABLE "books" ADD CONSTRAINT "uniq_rails_911563596f" UNIQUE ("a", "b")"#],
        &[r#"ALTER TABLE "books" DROP CONSTRAINT "uniq_rails_911563596f""#],
    )
    .await;
    runs(
        |s| {
            s.remove_unique_constraint("books", ["a", "b"]);
        },
        &[r#"ALTER TABLE "books" DROP CONSTRAINT "uniq_rails_911563596f""#],
        &[r#"ALTER TABLE "books" ADD CONSTRAINT "uniq_rails_911563596f" UNIQUE ("a", "b")"#],
    )
    .await;
    runs(
        |s| {
            s.add_unique_constraint("books", "a").name("uu");
        },
        &[r#"ALTER TABLE "books" ADD CONSTRAINT "uu" UNIQUE ("a")"#],
        &[r#"ALTER TABLE "books" DROP CONSTRAINT "uu""#],
    )
    .await;
    runs(
        |s| {
            s.remove_unique_constraint_named("books", "uu");
        },
        &[r#"ALTER TABLE "books" DROP CONSTRAINT "uu""#],
        &["migration 1 cannot be reversed: remove_unique_constraint books.uu (remove_unique_constraint is only reversible if given the columns)"],
    )
    .await;
    runs(
        |s| {
            s.change_table("books", |t| {
                t.unique_constraint("a");
            })
        },
        &[r#"ALTER TABLE "books" ADD CONSTRAINT "uniq_rails_9361c66f65" UNIQUE ("a")"#],
        &[r#"ALTER TABLE "books" DROP CONSTRAINT "uniq_rails_9361c66f65""#],
    )
    .await;
}

#[tokio::test]
async fn an_exclusion_constraint_goes_both_ways() {
    runs(|s| { s.add_exclusion_constraint("books", "a WITH =").using("gist"); }, &[r#"ALTER TABLE "books" ADD CONSTRAINT "excl_rails_419aeb1755" EXCLUDE USING gist (a WITH =)"#], &[r#"ALTER TABLE "books" DROP CONSTRAINT "excl_rails_419aeb1755""#]).await;
    runs(|s| { s.remove_exclusion_constraint("books", "a WITH =").using("gist"); }, &[r#"ALTER TABLE "books" DROP CONSTRAINT "excl_rails_419aeb1755""#], &[r#"ALTER TABLE "books" ADD CONSTRAINT "excl_rails_419aeb1755" EXCLUDE USING gist (a WITH =)"#]).await;
    runs(
        |s| {
            s.remove_exclusion_constraint_named("books", "ee");
        },
        &[r#"ALTER TABLE "books" DROP CONSTRAINT "ee""#],
        &["migration 1 cannot be reversed: remove_exclusion_constraint books.ee (remove_exclusion_constraint is only reversible if given an expression)"],
    )
    .await;
}

/// The way back removes them in the opposite order.
#[tokio::test]
async fn a_reference_brings_its_index_and_key() {
    runs(|s| { s.add_reference("books", "author", "authors").foreign_key(true); }, &[r#"ALTER TABLE "books" ADD COLUMN "author" bigint NOT NULL"#, r#"CREATE INDEX "index_books_on_author" ON "books" ("author")"#, r#"ALTER TABLE "books" ADD CONSTRAINT "fk_rails_1ec13d5d70" FOREIGN KEY ("author") REFERENCES "authors" ("id")"#], &[r#"ALTER TABLE "books" DROP CONSTRAINT "fk_rails_1ec13d5d70""#, r#"DROP INDEX "index_books_on_author""#, r#"ALTER TABLE "books" DROP COLUMN "author""#]).await;
    runs(|s| { s.add_reference("books", "author", "authors").foreign_key(true).if_not_exists(); }, &[r#"ALTER TABLE "books" ADD COLUMN IF NOT EXISTS "author" bigint NOT NULL"#, r#"CREATE INDEX IF NOT EXISTS "index_books_on_author" ON "books" ("author")"#, "-- foreign key books.fk_rails_1ec13d5d70: only if there is something to do", r#"ALTER TABLE "books" ADD CONSTRAINT "fk_rails_1ec13d5d70" FOREIGN KEY ("author") REFERENCES "authors" ("id")"#], &["-- foreign key books.fk_rails_1ec13d5d70: only if this migration did it", r#"ALTER TABLE "books" DROP CONSTRAINT "fk_rails_1ec13d5d70""#, "-- index books.index_books_on_author: only if this migration did it", r#"DROP INDEX "index_books_on_author""#, "-- column books.author: only if this migration did it", r#"ALTER TABLE "books" DROP COLUMN "author""#]).await;
    runs(|s| { s.remove_reference("books", "author", "authors").foreign_key(true); }, &[r#"ALTER TABLE "books" DROP CONSTRAINT "fk_rails_1ec13d5d70""#, r#"DROP INDEX "index_books_on_author""#, r#"ALTER TABLE "books" DROP COLUMN "author""#], &[r#"ALTER TABLE "books" ADD COLUMN "author" bigint NOT NULL"#, r#"CREATE INDEX "index_books_on_author" ON "books" ("author")"#, r#"ALTER TABLE "books" ADD CONSTRAINT "fk_rails_1ec13d5d70" FOREIGN KEY ("author") REFERENCES "authors" ("id")"#]).await;
    runs(|s| { s.remove_reference("books", "author", "authors").foreign_key(true).if_exists(); }, &["-- foreign key books.fk_rails_1ec13d5d70: only if there is something to do", r#"ALTER TABLE "books" DROP CONSTRAINT "fk_rails_1ec13d5d70""#, r#"DROP INDEX IF EXISTS "index_books_on_author""#, r#"ALTER TABLE "books" DROP COLUMN IF EXISTS "author""#], &["-- column books.author: only if this migration did it", r#"ALTER TABLE "books" ADD COLUMN "author" bigint NOT NULL"#, "-- index books.index_books_on_author: only if this migration did it", r#"CREATE INDEX "index_books_on_author" ON "books" ("author")"#, "-- foreign key books.fk_rails_1ec13d5d70: only if this migration did it", r#"ALTER TABLE "books" ADD CONSTRAINT "fk_rails_1ec13d5d70" FOREIGN KEY ("author") REFERENCES "authors" ("id")"#]).await;
}

#[tokio::test]
async fn a_conditional_call_says_so_in_its_sql() {
    runs(
        |s| {
            s.add_column_if_not_exists("books", "a", |c| {
                c.string().index();
            });
        },
        &[
            r#"ALTER TABLE "books" ADD COLUMN IF NOT EXISTS "a" varchar NOT NULL"#,
            r#"CREATE INDEX IF NOT EXISTS "index_books_on_a" ON "books" ("a")"#,
        ],
        &[
            "-- index books.index_books_on_a: only if this migration did it",
            r#"DROP INDEX "index_books_on_a""#,
            "-- column books.a: only if this migration did it",
            r#"ALTER TABLE "books" DROP COLUMN "a""#,
        ],
    )
    .await;
    runs(|s| { s.add_foreign_key("books", "authors").if_not_exists(); }, &["-- foreign key books.fk_rails_53d51ce16a: only if there is something to do", r#"ALTER TABLE "books" ADD CONSTRAINT "fk_rails_53d51ce16a" FOREIGN KEY ("author_id") REFERENCES "authors" ("id")"#], &["-- foreign key books.fk_rails_53d51ce16a: only if this migration did it", r#"ALTER TABLE "books" DROP CONSTRAINT "fk_rails_53d51ce16a""#]).await;
    runs(|s| { s.remove_foreign_key("books", "authors").if_exists(); }, &["-- foreign key books.fk_rails_53d51ce16a: only if there is something to do", r#"ALTER TABLE "books" DROP CONSTRAINT "fk_rails_53d51ce16a""#], &["-- foreign key books.fk_rails_53d51ce16a: only if this migration did it", r#"ALTER TABLE "books" ADD CONSTRAINT "fk_rails_53d51ce16a" FOREIGN KEY ("author_id") REFERENCES "authors" ("id")"#]).await;
}

#[tokio::test]
async fn what_cannot_be_reversed_cannot_be_reverted() {
    runs(
        |s| {
            s.add_unique_constraint("books", "a");
            s.revert(|s| {
                s.execute("x");
            });
        },
        &["migration 1 cannot be reversed: execute x (execute is only reversible if given the SQL that undoes it: use execute_with_down)"],
        &["migration 1 cannot be reversed: execute x (execute is only reversible if given the SQL that undoes it: use execute_with_down)"],
    )
    .await;
}

/// What a call is refused with.
fn refusal(call: fn(&mut Schema)) -> String {
    let one = Migrations::new().add(1, "one", F(call));
    one.recorded(1, Direction::Up).unwrap_err().to_string()
}

/// The key a table has already is not defined again.
#[test]
fn a_second_key_column_is_refused() {
    let refused = refusal(|s| {
        s.create_table("books", |t| {
            t.id();
            t.integer("id");
        });
    });
    assert!(
        refused.contains("you can't redefine the primary key column 'id' on 'books'"),
        "{refused}"
    );
    let refused = refusal(|s| {
        s.create_table("books", |t| {
            t.integer("n");
            t.integer("n");
        });
    });
    assert!(
        refused.contains("you can't define an already defined column 'n' on 'books'"),
        "{refused}"
    );
}

/// The prefix lengths MySQL would use are kept in the record, the last one of each column.
#[test]
fn the_lengths_of_an_index_are_recorded() {
    let one = Migrations::new().add(
        1,
        "one",
        F(|s| {
            s.add_index("books", ["a", "b"])
                .length("a", 1)
                .length("b", 2)
                .length("a", 3);
        }),
    );
    let recorded = one.recorded(1, Direction::Up).unwrap();
    let RecordedOp::AddIndex(index) = &recorded[0] else {
        panic!("{recorded:?}");
    };
    assert_eq!(index.lengths, [("b".to_owned(), 2), ("a".to_owned(), 3)]);
}

/// In a `change_table` a reference or an index goes without a condition.
#[tokio::test]
async fn a_block_removes_a_reference_and_an_index() {
    let made = plan(
        |s| {
            s.change_table("books", |t| {
                _ = t.remove_reference("author_id", "authors");
                _ = t.remove_index("title");
            });
        },
        Direction::Up,
    )
    .await;
    assert!(
        made.iter()
            .any(|l| l.contains(r#"DROP COLUMN "author_id""#)),
        "{made:?}"
    );
    assert!(
        made.iter()
            .any(|l| l.contains(r#"DROP INDEX "index_books_on_title""#)),
        "{made:?}"
    );
}

/// A constraint's own name has to fit too.
#[tokio::test]
async fn a_constraint_name_that_is_too_long_is_refused() {
    const LONG: &str = "a123456789012345678901234567890123456789012345678901234567890123456789";
    let calls: [fn(&mut Schema); 4] = [
        |s| _ = s.add_unique_constraint("books", ["a"]).name(LONG),
        |s| _ = s.add_exclusion_constraint("books", "a WITH =").name(LONG),
        |s| s.change_table("books", |t| _ = t.unique_constraint(["a"]).name(LONG)),
        |s| {
            s.change_table("books", |t| {
                _ = t.exclusion_constraint("a WITH =").name(LONG)
            })
        },
    ];
    for call in calls {
        let refused = plan(call, Direction::Up).await.concat();
        assert!(refused.contains("is too long (70 characters)"), "{refused}");
    }
}

/// The parts of a quoted name are measured, not the whole.
#[tokio::test]
async fn each_part_of_a_quoted_name_has_to_fit() {
    const FORTY: &str = "a123456789012345678901234567890123456789";
    thread_local!(static NAME: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) });
    let made = async |name: String| {
        NAME.set(name);
        let call: fn(&mut Schema) = |s| {
            let name = NAME.with_borrow(Clone::clone);
            s.create_table(&name, |t| _ = t.integer("n"));
        };
        plan(call, Direction::Up).await.concat()
    };
    for name in [
        format!("\"{FORTY}\".\"{FORTY}\""),
        format!("{FORTY}.\"{FORTY}\""),
    ] {
        let made = made(name).await;
        let wanted = format!("CREATE TABLE \"{FORTY}\".\"{FORTY}\"");
        assert!(made.starts_with(&wanted), "{made}");
    }
    let refused = made(format!("app.\"{FORTY}{FORTY}\"")).await;
    assert!(refused.contains("is too long (80 characters)"), "{refused}");
    let refused = made(format!("\"{FORTY}\"{FORTY}")).await;
    assert!(refused.contains("is too long"), "{refused}");
}

/// A temporary table is not unlogged, also when all tables are.
#[tokio::test]
async fn a_temporary_table_is_never_unlogged() {
    if !alone("LOCO_OWN_UNLOGGED", "1") {
        return;
    }
    loco_orm::migrate::set_create_unlogged_tables(true);
    let made = plan(
        |s| {
            s.create_table("lasting", |t| _ = t.integer("n"));
            s.create_table("passing", |t| {
                t.temporary();
                t.integer("n");
            });
        },
        Direction::Up,
    )
    .await;
    assert!(
        made[0].starts_with(r#"CREATE UNLOGGED TABLE "lasting""#),
        "{made:?}"
    );
    assert!(
        made[1].starts_with(r#"CREATE TEMPORARY TABLE "passing""#),
        "{made:?}"
    );
}

/// What a `datetime` is, is one setting for the whole program.
#[tokio::test]
async fn a_datetime_can_have_a_time_zone_everywhere() {
    if !alone("LOCO_OWN_DATETIME", "1") {
        return;
    }
    let make: fn(&mut Schema) = |s| {
        s.create_table("visits", |t| {
            t.datetime("at");
        });
    };
    let made = plan(make, Direction::Up).await.concat();
    assert!(
        made.contains(r#""at" timestamp(6)"#) && !made.contains("with time zone"),
        "{made}"
    );
    loco_orm::migrate::set_datetime_type(loco_orm::migrate::DatetimeType::Timestamptz);
    let made = plan(make, Direction::Up).await.concat();
    assert!(
        made.contains(r#""at" timestamp(6) with time zone"#),
        "{made}"
    );
}

/// Without a type the column goes, and what would bring it back is said.
#[tokio::test]
async fn a_column_removed_without_its_type_does_not_come_back() {
    runs(
        |s| {
            s.remove_column_with("books", "a", |c| {
                c.null();
            });
            s.remove_columns_with("books", ["b", "c"], |c| {
                c.null();
            });
        },
        &[
            r#"ALTER TABLE "books" DROP COLUMN "a""#,
            r#"ALTER TABLE "books" DROP COLUMN "b", DROP COLUMN "c""#,
        ],
        &["migration 1 cannot be reversed: remove_columns books.b, c (remove_columns is only reversible if given a type: use remove_columns_with)"],
    )
    .await;
    runs(
        |s| {
            s.change_table("books", |t| {
                t.remove_columns_with(["b", "c"], |c| {
                    c.null();
                });
            });
        },
        &[r#"ALTER TABLE "books" DROP COLUMN "b", DROP COLUMN "c""#],
        &["migration 1 cannot be reversed: remove_columns books.b, c (remove_columns is only reversible if given a type: use remove_columns_with)"],
    )
    .await;
}

/// `Migration[7.0]` drops an extension with what depends on it, `Migration[5.2]` reverts a comment
/// by writing it again.
#[tokio::test]
async fn the_older_versions_undo_extensions_and_comments_their_way() {
    let cascades = r#"DROP EXTENSION IF EXISTS "citext" CASCADE"#;
    let enables = r#"CREATE EXTENSION IF NOT EXISTS "citext""#;
    runs(
        |s| {
            s.compat(Compat::V7_0).enable_extension("citext");
        },
        &[enables],
        &[cascades],
    )
    .await;
    runs(
        |s| {
            s.compat(Compat::V7_1).disable_extension("citext");
        },
        &[r#"DROP EXTENSION IF EXISTS "citext""#],
        &[enables],
    )
    .await;
    let after = [
        r#"COMMENT ON TABLE "books" IS 'after'"#,
        r#"COMMENT ON COLUMN "books"."a" IS 'after'"#,
    ];
    let comments: fn(&mut Schema) = |s| {
        s.change_table_comment("books", Some("before"), Some("after"));
        s.change_column_comment("books", "a", Some("before"), Some("after"));
    };
    runs(
        comments,
        &after,
        &[
            r#"COMMENT ON COLUMN "books"."a" IS 'before'"#,
            r#"COMMENT ON TABLE "books" IS 'before'"#,
        ],
    )
    .await;
    runs(
        |s| {
            s.compat(Compat::V5_2);
            s.change_table_comment("books", Some("before"), Some("after"));
            s.change_column_comment("books", "a", Some("before"), Some("after"));
        },
        &after,
        &[after[1], after[0]],
    )
    .await;
}
