//! The SQL each schema call of a migration sends, forwards and backwards.
use loco_orm::migrate::prelude::*;
use loco_orm::migrate::ColType;
use loco_orm::Dialect;

use super::common::{sqlite, F};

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
        &["migration 1 cannot be reversed: remove_columns books.a, b"],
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
        &["migration 1 cannot be reversed: change_column_default books.a"],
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
        &["migration 1 cannot be reversed: change_column_default books.a"],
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
        &["DO $$…"],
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
        &[r#"DROP SCHEMA IF EXISTS "s1" CASCADE"#],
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
    runs(|s| s.create_schema_with("s1", true, true), &["configuration: migration 1 one: options `force` and `if_not_exists` cannot be used simultaneously"], &["configuration: migration 1 one: options `force` and `if_not_exists` cannot be used simultaneously; options `force` and `if_not_exists` cannot be used simultaneously"]).await;
    runs(
        |s| s.drop_schema_if_exists("s1"),
        &[r#"DROP SCHEMA IF EXISTS "s1" CASCADE"#],
        &[r#"CREATE SCHEMA IF NOT EXISTS "s1""#],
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
        &["migration 1 cannot be reversed: remove_unique_constraint books.uu"],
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
        &["migration 1 cannot be reversed: remove_exclusion_constraint books.ee"],
    )
    .await;
}

/// The way back removes them in the opposite order.
#[tokio::test]
async fn a_reference_brings_its_index_and_key() {
    runs(|s| { s.add_reference("books", "author", "authors").foreign_key(true); }, &[r#"ALTER TABLE "books" ADD COLUMN "author" bigint NOT NULL"#, r#"CREATE INDEX "index_books_on_author" ON "books" ("author")"#, r#"ALTER TABLE "books" ADD CONSTRAINT "fk_rails_1ec13d5d70" FOREIGN KEY ("author") REFERENCES "authors" ("id")"#], &[r#"ALTER TABLE "books" DROP CONSTRAINT "fk_rails_1ec13d5d70""#, r#"DROP INDEX "index_books_on_author""#, r#"ALTER TABLE "books" DROP COLUMN "author""#]).await;
    runs(|s| { s.add_reference("books", "author", "authors").foreign_key(true).if_not_exists(); }, &[r#"ALTER TABLE "books" ADD COLUMN IF NOT EXISTS "author" bigint NOT NULL"#, r#"CREATE INDEX IF NOT EXISTS "index_books_on_author" ON "books" ("author")"#, r#"ALTER TABLE "books" ADD CONSTRAINT "fk_rails_1ec13d5d70" FOREIGN KEY ("author") REFERENCES "authors" ("id")"#], &[r#"ALTER TABLE "books" DROP CONSTRAINT "fk_rails_1ec13d5d70""#, r#"DROP INDEX "index_books_on_author""#, r#"ALTER TABLE "books" DROP COLUMN "author""#]).await;
    runs(|s| { s.remove_reference("books", "author", "authors").foreign_key(true); }, &[r#"ALTER TABLE "books" DROP CONSTRAINT "fk_rails_1ec13d5d70""#, r#"DROP INDEX "index_books_on_author""#, r#"ALTER TABLE "books" DROP COLUMN "author""#], &[r#"ALTER TABLE "books" ADD COLUMN "author" bigint NOT NULL"#, r#"CREATE INDEX "index_books_on_author" ON "books" ("author")"#, r#"ALTER TABLE "books" ADD CONSTRAINT "fk_rails_1ec13d5d70" FOREIGN KEY ("author") REFERENCES "authors" ("id")"#]).await;
    runs(|s| { s.remove_reference("books", "author", "authors").foreign_key(true).if_exists(); }, &[r#"ALTER TABLE "books" DROP CONSTRAINT "fk_rails_1ec13d5d70""#, r#"DROP INDEX IF EXISTS "index_books_on_author""#, r#"ALTER TABLE "books" DROP COLUMN IF EXISTS "author""#], &[r#"ALTER TABLE "books" ADD COLUMN "author" bigint NOT NULL"#, r#"CREATE INDEX "index_books_on_author" ON "books" ("author")"#, r#"ALTER TABLE "books" ADD CONSTRAINT "fk_rails_1ec13d5d70" FOREIGN KEY ("author") REFERENCES "authors" ("id")"#]).await;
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
            r#"DROP INDEX "index_books_on_a""#,
            r#"ALTER TABLE "books" DROP COLUMN "a""#,
        ],
    )
    .await;
    runs(|s| { s.add_foreign_key("books", "authors").if_not_exists(); }, &[r#"ALTER TABLE "books" ADD CONSTRAINT "fk_rails_53d51ce16a" FOREIGN KEY ("author_id") REFERENCES "authors" ("id")"#], &[r#"ALTER TABLE "books" DROP CONSTRAINT "fk_rails_53d51ce16a""#]).await;
    runs(|s| { s.remove_foreign_key("books", "authors").if_exists(); }, &[r#"ALTER TABLE "books" DROP CONSTRAINT "fk_rails_53d51ce16a""#], &[r#"ALTER TABLE "books" ADD CONSTRAINT "fk_rails_53d51ce16a" FOREIGN KEY ("author_id") REFERENCES "authors" ("id")"#]).await;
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
        &["migration 1 cannot be reversed: execute x"],
        &["migration 1 cannot be reversed: execute x"],
    )
    .await;
}
