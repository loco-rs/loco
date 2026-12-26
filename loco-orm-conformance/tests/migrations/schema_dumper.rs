//! `schema_dumper_test.rb`.
//!
//! Rails dumps `schema.rb`; loco-orm dumps the same schema as migration source (SPEC
//! §10.9, `Db::dump_schema`). A Rails `assert_match` on `schema.rb` is checked with
//! `check_match`: the port states the Rails regexp as the regexp that loco-orm's
//! dump is meant to satisfy, and the oracle supplies whether Rails asserted it or
//! refuted it. Spelling differences are systematic (D129): `create_table "x"` is
//! `s.create_table("x", |t| {`, `null: false` is the absence of `.null()`, a Rails
//! `id: false` is a table without `t.id()`, `t.index [..], name:` is
//! `t.index([..]).name(..)`.
use loco_orm::migrate::{Compat, DatetimeType, DumpOptions};
use loco_orm_conformance::mig::{Mig, Step};
use loco_orm_conformance::oracle::check_held;
use loco_orm_conformance::oracle::{known_gap, Dialect};
use loco_orm_conformance::prelude::*;
use std::fmt::Write as _;

async fn dump_all(cx: &Cx, options: DumpOptions) -> String {
    cx.db()
        .dump_schema(&options)
        .await
        .unwrap_or_else(|e| panic!("dump: {e}"))
        .render()
}

/// `dump_table_schema(*tables)`.
async fn dump_tables(cx: &Cx, tables: &[&str]) -> String {
    dump_all(cx, DumpOptions::new().only(tables)).await
}

async fn mig_dump(m: &Mig, options: DumpOptions) -> String {
    m.db()
        .dump_schema(&options)
        .await
        .unwrap_or_else(|e| panic!("dump: {e}"))
        .render()
}

/// The lines of `text` that contain `needle` (`output.split(/\n/).grep(..)`).
fn grep<'a>(text: &'a str, needle: &str) -> Vec<&'a str> {
    text.lines().filter(|l| l.contains(needle)).collect()
}

#[tokio::test]
async fn schema_dumper__test_dump_schema_versions_with_empty_versions() {
    let mut m = Mig::new().await;
    m.apply(|_| {}).await.unwrap_or_else(|e| panic!("{e}"));
    m.execute("DELETE FROM schema_migrations")
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    let info = m.db().dump_schema_versions().await;
    let info = info.unwrap_or_else(|e| panic!("{e}"));
    check_match("L24", &info, "INSERT INTO");
}

#[tokio::test]
async fn schema_dumper__test_dump_schema_versions_outputs_lexically_reverse_ordered_versions_regardless_of_database_order(
) {
    let mut m = Mig::new().await;
    m.apply(|_| {}).await.unwrap_or_else(|e| panic!("{e}"));
    m.execute("DELETE FROM schema_migrations")
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    for v in ["20100201010101", "20100301010101", "20100101010101"] {
        m.execute(&format!(
            "INSERT INTO schema_migrations (version, name, applied_at, dirty, completed_operations) \
             VALUES ({v}, 'v{v}', CURRENT_TIMESTAMP, {}, 0)",
            if m.db().dialect() == loco_orm::Dialect::Postgres { "false" } else { "0" }
        ))
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    }
    let info = m.db().dump_schema_versions().await;
    check("L40", &info);
}

#[tokio::test]
async fn schema_dumper__test_schema_dump_include_migration_version() {
    // `ActiveRecord::Schema[8.1].define`: the dump names the release whose defaults it was
    // written for, so a later release still loads the same schema. Ours has no such line.
    if known_gap(Dialect::Sqlite, "dump-release") || known_gap(Dialect::Postgres, "dump-release") {
        return;
    }
    let cx = Cx::new(&[]).await;
    let out = dump_all(&cx, DumpOptions::new()).await;
    check_match("L47", &out, r"s\.compat\(Compat::V8_1\);");
}

#[tokio::test]
async fn schema_dumper__test_schema_dump() {
    let cx = Cx::new(&[]).await;
    let out = dump_all(&cx, DumpOptions::new()).await;
    check_match("L52", &out, r#"create_table\("accounts""#);
    check_match("L53", &out, r#"create_table\("authors""#);
    // `(?<=, ) do |t|`: a block opener after a dangling comma.
    check_match("L54", &out, r",\s*,|,\s*\)");
    check_match("L55", &out, r#"create_table\("schema_migrations""#);
    check_match("L56", &out, r#"create_table\("ar_internal_metadata""#);
}

#[tokio::test]
async fn schema_dumper__test_schema_dump_excludes_sqlite_sequence() {
    let cx = Cx::new(&[]).await;
    let out = dump_all(&cx, DumpOptions::new()).await;
    check_match("L66", &out, r#"create_table\("sqlite_sequence""#);
}

#[tokio::test]
async fn schema_dumper__test_schema_dump_includes_camelcase_table_name() {
    let cx = Cx::new(&[]).await;
    let out = dump_all(&cx, DumpOptions::new()).await;
    check_match("L71", &out, r#"create_table\("CamelCase""#);
}

#[tokio::test]
async fn schema_dumper__test_no_dump_errors() {
    let cx = Cx::new(&[]).await;
    let dump = cx
        .db()
        .dump_schema(&DumpOptions::new())
        .await
        .unwrap_or_else(|e| panic!("dump: {e}"));
    // Rails writes `# Could not dump table` into the text; here the dump lists what it left out.
    // The `arel` schema of the conformance database is outside the dumped one.
    let left_out: Vec<String> = dump
        .not_dumped
        .iter()
        .filter(|what| !what.starts_with("schema arel") && !what.contains(" arel."))
        .map(|what| format!("# Could not dump table {what}"))
        .collect();
    check_match("L108", &left_out.join("\n"), r"\# Could not dump table");
}

#[tokio::test]
async fn schema_dumper__test_schema_dump_includes_not_null_columns() {
    let cx = Cx::new(&[]).await;
    let out = dump_all(
        &cx,
        DumpOptions::new().ignore_where(|n| !n.starts_with('r')),
    )
    .await;
    // `null: false`: a column line without `.null()`.
    check_match(
        "L113",
        &out,
        r#"^\s+t\.\w+\("\w+"(?:, \d+(?:, \d+)?)?\)(?:\.(?:limit|default|default_sql|precision)\([^)]*\))*;$"#,
    );
}

#[tokio::test]
async fn schema_dumper__test_schema_dump_includes_limit_constraint_for_integer_columns() {
    let cx = Cx::new(&[]).await;
    let out = dump_tables(&cx, &["integer_limits"]).await;
    check_match(
        "L119",
        &out,
        r#"t\.integer\("c_int_without_limit"\)(?:\.null\(\))?;"#,
    );
    if cx.dialect() == Dialect::Postgres {
        // smallint is `small_integer`; Rails' limit 2.
        check_match("L122", &out, r#"t\.small_integer\("c_int_1"\)"#);
        check_match("L123", &out, r#"t\.small_integer\("c_int_2"\)"#);
        check_match("L126", &out, r#"t\.integer\("c_int_3"\)(?:\.null\(\))?;"#);
        check_match("L127", &out, r#"t\.integer\("c_int_4"\)(?:\.null\(\))?;"#);
        for (key, n) in [("L147", 5), ("L148", 6), ("L149", 7), ("L150", 8)] {
            check_match(
                key,
                &out,
                &format!(r#"t\.bigint\("c_int_{n}"\)(?:\.null\(\))?;"#),
            );
        }
    } else {
        for (key, n) in [
            ("L135", 1),
            ("L136", 2),
            ("L137", 3),
            ("L138", 4),
            ("L142", 5),
            ("L143", 6),
            ("L144", 7),
            ("L145", 8),
        ] {
            check_match(
                key,
                &out,
                &format!(r#"t\.integer\("c_int_{n}"\)\.limit\({n}\)"#),
            );
        }
    }
}

#[tokio::test]
async fn schema_dumper__test_schema_dump_with_string_ignored_table() {
    let cx = Cx::new(&[]).await;
    let out = dump_tables(&cx, &["authors"]).await;
    check_match("L156", &out, r#"create_table\("accounts""#);
    check_match("L157", &out, r#"create_table\("authors""#);
    check_match("L158", &out, r#"create_table\("schema_migrations""#);
    check_match("L159", &out, r#"create_table\("ar_internal_metadata""#);
}

#[tokio::test]
async fn schema_dumper__test_schema_dump_with_regexp_ignored_table() {
    // `courses` and `colleges` live in Rails' second database; here they are scratch tables.
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table("colleges", |t| {
            t.id();
            t.string("name");
        });
        s.create_table("courses", |t| {
            t.id();
            t.bigint("college_id").index();
            t.string("name");
        });
    })
    .await
    .unwrap_or_else(|e| panic!("migrate: {e}"));
    // `ignore_tables = [/^courses/]`.
    let out = mig_dump(
        &m,
        DumpOptions::new().ignore_where(|n| n.starts_with("courses")),
    )
    .await;
    check_match("L164", &out, r#"create_table\("courses""#);
    check_match("L165", &out, r#"create_table\("colleges""#);
    check_match("L166", &out, r#"create_table\("schema_migrations""#);
    check_match("L167", &out, r#"create_table\("ar_internal_metadata""#);
}

/// Rails' spelling of a dumped index (`t.index ["a", "b"], name: "n", order: { b: :desc }`),
/// read from the line loco-orm dumps. A call this does not know is kept as it is written, so
/// the oracle sees it.
fn rails_index(line: &str) -> String {
    let call = regex::Regex::new(r#"^\.?([\w.]+)\(((?:"(?:[^"\\]|\\.)*"|[^()"])*)\)"#)
        .unwrap_or_else(|e| panic!("{e}"));
    let columns = |args: &str| -> Vec<String> {
        args.trim_matches(['[', ']'])
            .split(", ")
            .map(|c| c.trim_matches('"').to_owned())
            .collect()
    };
    let mut rest = line.trim().trim_end_matches(';');
    let (mut on, mut desc, mut out) = (Vec::new(), Vec::new(), String::new());
    while let Some(c) = call.captures(rest) {
        let args = &c[2];
        match &c[1] {
            "t.index" => {
                on = columns(args);
                let _ = write!(out, "t.index {on:?}");
            }
            "name" => {
                let _ = write!(out, ", name: {args}");
            }
            "where_" => {
                let _ = write!(out, ", where: {args}");
            }
            "nulls_not_distinct" => out.push_str(", nulls_not_distinct: true"),
            "desc" => desc.extend(columns(args)),
            _ => out.push_str(&c[0]),
        }
        rest = &rest[c[0].len()..];
    }
    out.push_str(rest);
    if !desc.is_empty() && desc == on {
        out.push_str(", order: :desc");
    } else if !desc.is_empty() {
        let each: Vec<String> = desc.iter().map(|c| format!("{c}: :desc")).collect();
        let _ = write!(out, ", order: {{ {} }}", each.join(", "));
    }
    out
}

/// `dump_table_schema("companies").split(/\n/).grep(/t\.index.*name/).first.strip`.
async fn companies_index(cx: &Cx, name: &str) -> String {
    let out = companies(cx).await;
    let line = grep(&out, name)
        .into_iter()
        .find(|l| l.contains("t.index"))
        .unwrap_or_else(|| panic!("no index {name}: {out}"));
    rails_index(line)
}

async fn companies(cx: &Cx) -> String {
    dump_tables(cx, &["companies"]).await
}

#[tokio::test]
async fn schema_dumper__test_schema_dumps_index_columns_in_right_order() {
    let cx = Cx::new(&[]).await;
    check("L179", &companies_index(&cx, "company_index").await);
}

#[tokio::test]
async fn schema_dumper__test_schema_dumps_partial_indices() {
    let cx = Cx::new(&[]).await;
    check("L188", &companies_index(&cx, "company_partial_index").await);
}

#[tokio::test]
async fn schema_dumper__test_schema_dumps_nulls_not_distinct() {
    let cx = Cx::new(&[]).await;
    // PostgreSQL 15 reports `NULLS NOT DISTINCT`; SQLite has none, so Rails and
    // loco-orm dump the plain index there.
    let line = companies_index(&cx, "company_nulls_not_distinct").await;
    check(
        if cx.dialect() == Dialect::Postgres {
            "L197"
        } else {
            "L199"
        },
        &line,
    );
}

#[tokio::test]
async fn schema_dumper__test_schema_dumps_index_sort_order() {
    let cx = Cx::new(&[]).await;
    check(
        "L206",
        &companies_index(&cx, "index_companies_on_name_and_rating").await,
    );
}

#[tokio::test]
async fn schema_dumper__test_schema_dumps_index_length() {
    let cx = Cx::new(&[]).await;
    // Prefix lengths are MySQL's; the other adapters dump the plain index.
    check(
        "L217",
        &companies_index(&cx, "index_companies_on_name_and_description").await,
    );
}

#[tokio::test]
async fn schema_dumper__test_schema_dump_expression_indices() {
    let cx = Cx::new(&[]).await;
    let out = companies(&cx).await;
    let key = if cx.dialect() == Dialect::Postgres {
        "L310"
    } else {
        "L314"
    };
    check_match(
        key,
        &out,
        r#"\.expression\("\(?CASE.+lower\(name(?:::text)?\).+END\) DESC"\)\.name\("company_expression_index"\)"#,
    );
}

#[tokio::test]
async fn schema_dumper__test_schema_dumps_check_constraints() {
    let cx = Cx::new(&[]).await;
    let out = dump_tables(&cx, &["products"]).await;
    let lines = grep(&out, "products_price_check");
    let line = lines.first().unwrap_or_else(|| panic!("no check: {out}"));
    // `t.check_constraint(name, expression);`, in Rails' argument order.
    let written = regex::Regex::new(r#"^\s*t\.check_constraint\(("[^"]+"), ("[^"]+")\);$"#)
        .unwrap_or_else(|e| panic!("{e}"));
    let line = written
        .replace(line, "t.check_constraint $2, name: $1")
        .into_owned();
    check("L234", &line);
}

#[tokio::test]
async fn schema_dumper__test_schema_dumps_exclusion_constraints() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let out = dump_tables(&cx, &["test_exclusion_constraints"]).await;
    check("L244", &grep(&out, "test_exclusion_constraints_").len());
    for (key, name, a, b, deferred) in [
        ("L245", "date", "start_date", "end_date", ""),
        (
            "L246",
            "valid",
            "valid_from",
            "valid_to",
            " DEFERRABLE INITIALLY IMMEDIATE",
        ),
        (
            "L247",
            "transaction",
            "transaction_from",
            "transaction_to",
            " DEFERRABLE INITIALLY DEFERRED",
        ),
    ] {
        check_match(
            key,
            &out,
            &format!(
                r#"ADD CONSTRAINT \\"test_exclusion_constraints_{name}_overlap\\" EXCLUDE USING gist \(daterange\({a}, {b}\) WITH &&\) WHERE \(\({a} IS NOT NULL\) AND \({b} IS NOT NULL\)\){deferred}"\);"#
            ),
        );
    }
}

#[tokio::test]
async fn schema_dumper__test_schema_dumps_unique_constraints() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let out = dump_tables(&cx, &["test_unique_constraints"]).await;
    check("L256", &grep(&out, " UNIQUE").len());
    let pre = r#"ADD CONSTRAINT \\"test_unique_constraints_position_"#;
    check_match(
        "L257",
        &out,
        &format!(r#"{pre}deferrable_false\\" UNIQUE \(\\"position_1\\"\)""#),
    );
    check_match(
        "L258",
        &out,
        &format!(
            r#"{pre}deferrable_immediate\\" UNIQUE \(\\"position_2\\"\) DEFERRABLE INITIALLY IMMEDIATE"#
        ),
    );
    check_match(
        "L259",
        &out,
        &format!(
            r#"{pre}deferrable_deferred\\" UNIQUE \(\\"position_3\\"\) DEFERRABLE INITIALLY DEFERRED"#
        ),
    );
    check_match(
        "L260",
        &out,
        &format!(r#"{pre}nulls_not_distinct\\" UNIQUE NULLS NOT DISTINCT \(\\"position_4\\"\)"#),
    );
}

#[tokio::test]
async fn schema_dumper__test_schema_does_not_dump_unique_constraints_as_indexes() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let out = dump_tables(&cx, &["test_unique_constraints"]).await;
    let indexes = out
        .lines()
        .filter(|l| l.contains("t.index") && l.contains(".unique()"))
        .count();
    check("L267", &indexes);
}

#[tokio::test]
async fn schema_dumper__test_schema_dump_should_honor_nonstandard_primary_keys() {
    let cx = Cx::new(&[]).await;
    let out = dump_all(&cx, DumpOptions::new()).await;
    check_held(
        "L274",
        &["refute_nil"],
        out.contains(r#"create_table("movies""#),
    );
    // `primary_key: "movieid"`: the key column carries `.primary_key()`.
    check_match(
        "L275",
        &out,
        r#"create_table\("movies".*\n\s+t\.\w+\("movieid"\)\.primary_key\(\)"#,
    );
}

#[tokio::test]
async fn schema_dumper__test_schema_dump_should_use_false_as_default() {
    let cx = Cx::new(&[]).await;
    let out = dump_tables(&cx, &["booleans"]).await;
    check_match(
        "L280",
        &out,
        r#"t\.boolean\("has_fun"\)[^\n]*\.default\(false\)"#,
    );
}

#[tokio::test]
async fn schema_dumper__test_schema_dump_does_not_include_limit_for_text_field() {
    let cx = Cx::new(&[]).await;
    let out = dump_tables(&cx, &["admin_users"]).await;
    check_match("L285", &out, r#"t\.text\("params"\)(?:\.null\(\))?;$"#);
}

#[tokio::test]
async fn schema_dumper__test_schema_dump_does_not_include_limit_for_binary_field() {
    let cx = Cx::new(&[]).await;
    let out = dump_tables(&cx, &["binaries"]).await;
    check_match("L290", &out, r#"t\.binary\("data"\)(?:\.null\(\))?;$"#);
}

#[tokio::test]
async fn schema_dumper__test_schema_dump_does_not_include_limit_for_float_field() {
    let cx = Cx::new(&[]).await;
    let out = dump_tables(&cx, &["numeric_data"]).await;
    check_match(
        "L295",
        &out,
        r#"t\.float\("temperature"\)(?:\.null\(\))?;$"#,
    );
}

#[tokio::test]
async fn schema_dumper__test_schema_dump_aliased_types() {
    let cx = Cx::new(&[]).await;
    let out = dump_all(&cx, DumpOptions::new()).await;
    check_match("L300", &out, r#"t\.binary\("blob_data"\)(?:\.null\(\))?;$"#);
    check_match("L301", &out, r#"t\.decimal_unbounded\("numeric_number"\)"#);
}

#[tokio::test]
async fn schema_dumper__test_schema_dump_includes_decimal_options() {
    let cx = Cx::new(&[]).await;
    let out = dump_all(
        &cx,
        DumpOptions::new().ignore_where(|n| !n.starts_with('n')),
    )
    .await;
    check_match(
        "L369",
        &out,
        r#"t\.decimal\("decimal_number_with_default", 3, 2\)[^\n]*\.default_sql\("2\.78"\)"#,
    );
}

#[tokio::test]
async fn schema_dumper__test_schema_dump_includes_bigint_default() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let out = dump_tables(&cx, &["defaults"]).await;
    check_match(
        "L375",
        &out,
        r#"t\.bigint\("bigint_default"\)[^\n]*\.default\(0\)"#,
    );
}

#[tokio::test]
async fn schema_dumper__test_schema_dump_includes_limit_on_array_type() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let out = dump_tables(&cx, &["bigint_array"]).await;
    check_match(
        "L380",
        &out,
        r#"t\.array\("big_int_data_points", \|e\| \{ e\.bigint\(\); \}\)"#,
    );
}

#[tokio::test]
async fn schema_dumper__test_schema_dump_allows_array_of_decimal_defaults() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let out = dump_tables(&cx, &["bigint_array"]).await;
    check_match(
        "L385",
        &out,
        r#"t\.array\("decimal_array_default", \|e\| \{ e\.decimal_unbounded\(\); \}\)[^\n]*\.default_sql\("'\{1\.23,3\.45\}'"\)"#,
    );
}

#[tokio::test]
async fn schema_dumper__test_schema_dump_include_limit_for_float4_field() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let out = dump_tables(&cx, &["numeric_data"]).await;
    // Rails' `float limit: 24` is a 4-byte float: Loco's `t.real` (`t.float` is `double precision`, as in Rails).
    check_match(
        "L433",
        &out,
        r#"t\.real\("temperature_with_limit"\)(?:\.null\(\))?;$"#,
    );
}

#[tokio::test]
async fn schema_dumper__test_schema_dump_keeps_large_precision_integer_columns_as_decimal() {
    let cx = Cx::new(&[]).await;
    let out = dump_all(&cx, DumpOptions::new()).await;
    check_match("L462", &out, r#"t\.decimal\("atoms_in_universe", 55, 0\)"#);
}

#[tokio::test]
async fn schema_dumper__test_schema_dump_keeps_id_column_when_id_is_false_and_id_column_added() {
    let cx = Cx::new(&[]).await;
    let out = dump_all(&cx, DumpOptions::new()).await;
    check_held(
        "L468",
        &["refute_nil"],
        out.contains(r#"create_table("goofy_string_id""#),
    );
    // `id: false` is a table that starts without `t.id()`; the `id` column is a plain
    // NOT NULL string.
    let first = r#"create_table\("goofy_string_id", \|t\| \{\n\s+t\.string\("id"\);"#;
    check_match("L469", &out, first);
    check_match("L470", &out, first);
}

#[tokio::test]
async fn schema_dumper__test_schema_dump_keeps_id_false_when_id_is_false_and_unique_not_null_column_added(
) {
    let cx = Cx::new(&[]).await;
    let out = dump_all(&cx, DumpOptions::new()).await;
    check_match(
        "L475",
        &out,
        r#"create_table\("string_key_objects", \|t\| \{\n\s+t\.string\("id"\);"#,
    );
}

#[tokio::test]
async fn schema_dumper__test_foreign_keys_are_dumped_at_the_bottom_to_circumvent_dependency_issues()
{
    let cx = Cx::new(&[]).await;
    let out = dump_all(&cx, DumpOptions::new()).await;
    check_match(
        "L481",
        &out,
        r#"^\s+s\.add_foreign_key\("fk_test_has_fk"[^\n]+\n\s+s\.add_foreign_key\("lessons_students""#,
    );
}

#[tokio::test]
async fn schema_dumper__test_do_not_dump_foreign_keys_for_ignored_tables() {
    let cx = Cx::new(&[]).await;
    let out = dump_tables(&cx, &["authors"]).await;
    let key = regex::Regex::new(r#"(?m)^\s*s\.add_foreign_key\("([^"]+)".+$"#)
        .unwrap_or_else(|e| panic!("{e}"));
    let tables: Vec<&str> = key
        .captures_iter(&out)
        .map(|c| c.extract::<1>().1[0])
        .collect();
    check("L486", &tables);
}

#[tokio::test]
async fn schema_dumper__test_do_not_dump_foreign_keys_when_bypassed_by_config() {
    // `foreign_keys: false` in the configuration of an SQLite connection. Rails dumps an empty
    // database; this one has both tables and is asked for both keys.
    let _cx = Cx::new(&[]).await;
    let db = loco_orm::Db::connect_with(
        loco_orm::ConnectOptions::new("sqlite::memory:")
            .max_connections(1)
            .foreign_keys(false),
    )
    .await
    .unwrap_or_else(|e| panic!("connect: {e}"));
    let step = Step::new(|s| {
        for table in [
            "fk_test_has_pk",
            "fk_test_has_fk",
            "students",
            "lessons_students",
        ] {
            s.create_table(table, |t| {
                t.id();
                t.bigint("fk_id");
                t.bigint("student_id");
            });
        }
        s.add_foreign_key("fk_test_has_fk", "fk_test_has_pk")
            .column("fk_id");
        s.add_foreign_key("lessons_students", "students")
            .column("student_id");
    });
    loco_orm::migrate::Migrator::new(
        &db,
        loco_orm::migrate::Migrations::new().add(1, "keys", step),
    )
    .up()
    .await
    .unwrap_or_else(|e| panic!("migrate: {e}"));
    let out = db
        .dump_schema(&DumpOptions::new())
        .await
        .unwrap_or_else(|e| panic!("dump: {e}"))
        .render();
    if !out.contains(r#"create_table("lessons_students""#) {
        panic!("the tables are not in the dump: {out}");
    }
    check_match(
        "L500",
        &out,
        r#"^\s+s\.add_foreign_key\("fk_test_has_fk"[^\n]+\n\s+s\.add_foreign_key\("lessons_students""#,
    );
}

#[tokio::test]
async fn schema_dumper__test_schema_dump_with_table_name_prefix_and_suffix() {
    let mut m = Mig::new().await;
    cat_tables(&mut m, "foo_", "_bar").await;
    let out = mig_dump(
        &m,
        DumpOptions::new()
            .table_name("foo_", "_bar")
            .only(&["cat_owners", "cats"]),
    )
    .await;
    check_match("L536", &out, r#"create_table\("cat_owners""#);
    check_match("L537", &out, r#"create_table\("cats""#);
    check_match(
        "L538",
        &out,
        r#"t\.index\("name"\)\.name\("index_foo_cats_bar_on_name"\)"#,
    );
    check_match("L539", &out, r#"create_table\("foo_.+_bar""#);
    check_match("L540", &out, r#"add_index\("foo_.+_bar""#);
    check_match("L541", &out, r#"create_table\("schema_migrations""#);
    check_match("L542", &out, r#"create_table\("ar_internal_metadata""#);
    check_match(
        "L545",
        &out,
        r#"s\.add_foreign_key\("cats", "cat_owners"\)\.column\("owner_id"\)"#,
    );
    check_match("L546", &out, r#"add_foreign_key\("foo_.+_bar""#);
    check_match("L547", &out, r#"add_foreign_key\("[^"]+", "foo_.+_bar""#);
}

#[tokio::test]
async fn schema_dumper__test_schema_dump_with_table_name_prefix_and_suffix_regexp_escape() {
    let mut m = Mig::new().await;
    cat_tables(&mut m, "foo$", "$bar").await;
    let out = mig_dump(
        &m,
        DumpOptions::new()
            .table_name("foo$", "$bar")
            .only(&["cat_owners", "cats"]),
    )
    .await;
    check_match("L568", &out, r#"create_table\("cat_owners""#);
    check_match("L569", &out, r#"create_table\("cats""#);
    check_match(
        "L570",
        &out,
        r#"t\.index\("name"\)\.name\("index_foo\$cats\$bar_on_name"\)"#,
    );
    check_match("L571", &out, r#"create_table\("foo\$.+\$bar""#);
    check_match("L572", &out, r#"add_index\("foo\$.+\$bar""#);
    check_match("L573", &out, r#"create_table\("schema_migrations""#);
    check_match("L574", &out, r#"create_table\("ar_internal_metadata""#);
    check_match(
        "L577",
        &out,
        r#"s\.add_foreign_key\("cats", "cat_owners"\)\.column\("owner_id"\)"#,
    );
    check_match("L578", &out, r#"add_foreign_key\("foo\$.+\$bar""#);
    check_match("L579", &out, r#"add_foreign_key\("[^"]+", "foo\$.+\$bar""#);
}

/// `CreateCatMigration` under `table_name_prefix`/`suffix`: a migration written with
/// the prefix and suffix spelled out (loco-orm has no ambient table name prefix).
async fn cat_tables(m: &mut Mig, prefix: &'static str, suffix: &'static str) {
    m.apply(move |s| {
        let owners = format!("{prefix}cat_owners{suffix}");
        let cats = format!("{prefix}cats{suffix}");
        s.create_table(&owners, |t| {
            t.id();
        });
        s.create_table(&cats, |t| {
            t.id();
            t.string("name").null();
            t.bigint("owner_id").null().index();
        });
        s.add_index(&cats, "name");
        s.add_foreign_key(&cats, &owners).column("owner_id");
    })
    .await
    .unwrap_or_else(|e| panic!("migrate: {e}"));
}

#[tokio::test]
async fn schema_dumper__test_schema_dump_with_table_name_prefix_and_ignoring_tables() {
    let mut m = Mig::new().await;
    // Under `table_name_prefix = "omg_"` Rails' `create_table("cats")` is `omg_cats`
    // and `create_table("omg_cats")` is `omg_omg_cats`.
    m.apply(|s| {
        s.create_table("omg_cats", |t| {
            t.id();
        });
        s.create_table("omg_omg_cats", |t| {
            t.id();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("migrate: {e}"));
    let out = mig_dump(&m, DumpOptions::new().table_name("omg_", "").ignore("cats")).await;
    check_match("L612", &out, r#"create_table\("omg_cats""#);
    check_match("L613", &out, r#"create_table\("cats""#);
}

#[tokio::test]
async fn schema_dumper__test_schema_dump_includes_extensions() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    // `connection.stub(:extensions, ["hstore"])`: the dump read back, with its extension list set.
    let mut dump = cx
        .db()
        .dump_schema(&DumpOptions::new())
        .await
        .unwrap_or_else(|e| panic!("dump: {e}"));
    dump.extensions = vec!["hstore".to_owned()];
    let out = dump.render();
    check_match("L404", &out, "// These are extensions that must be enabled");
    check_match("L405", &out, r#"s\.enable_extension\("hstore"\)"#);
    dump.extensions = Vec::new();
    let out = dump.render();
    check_match("L410", &out, "// These are extensions that must be enabled");
    check_match("L411", &out, "enable_extension");
}

#[tokio::test]
async fn schema_dumper__test_schema_dump_includes_extensions_in_alphabetic_order() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let mut dump = cx
        .db()
        .dump_schema(&DumpOptions::new())
        .await
        .unwrap_or_else(|e| panic!("dump: {e}"));
    let re =
        regex::Regex::new(r#"s\.enable_extension\("(.+?)"\)"#).unwrap_or_else(|e| panic!("{e}"));
    let enabled =
        |text: &str| -> Vec<String> { re.captures_iter(text).map(|c| c[1].to_owned()).collect() };
    for (key, order) in [
        ("L421", ["hstore", "uuid-ossp", "xml2"]),
        ("L427", ["uuid-ossp", "xml2", "hstore"]),
    ] {
        dump.extensions = order.iter().map(|s| (*s).to_owned()).collect();
        check(key, &enabled(&dump.render()));
    }
}

#[tokio::test]
async fn schema_dumper__test_schema_dump_keeps_enum_intact_if_it_contains_comma() {
    if rails_skipped() {
        return;
    }
    let mut m = Mig::new().await;
    m.apply(|s| s.create_enum("enum_with_comma", ["value1", "value,2", "value3"]))
        .await
        .unwrap_or_else(|e| panic!("migrate: {e}"));
    let out = mig_dump(&m, DumpOptions::new()).await;
    check_match(
        "L452",
        &out,
        r#"s\.create_enum\("enum_with_comma", \["value1", "value,2", "value3"\]\)"#,
    );
}

/// The dump of a `timestamps` table: `datetime` and `timestamp_naive` (Rails' `:timestamp`) are
/// without a time zone, `timestamp` (Rails' `:timestamptz`) with one (SPEC §10.3).
async fn timestamps_dump(
    f: impl Fn(&mut loco_orm::migrate::Schema) + Send + Sync + 'static,
) -> (Mig, String) {
    let mut m = Mig::new().await;
    m.apply(f).await.unwrap_or_else(|e| panic!("migrate: {e}"));
    let out = mig_dump(&m, DumpOptions::new().only(&["timestamps"])).await;
    (m, out)
}

#[tokio::test]
async fn schema_dumper__test_schema_dump_with_correct_timestamp_types_via_create_table_and_t_column(
) {
    if rails_skipped() {
        return;
    }
    let (_m, out) = timestamps_dump(|s| {
        s.create_table("timestamps", |t| {
            t.id();
            t.datetime("this_should_remain_datetime");
            t.timestamp_naive("this_is_an_alias_of_datetime");
            t.timestamp_naive("without_time_zone");
            t.timestamp("with_time_zone");
        });
    })
    .await;
    check(
        "L643",
        &out.contains(r#"t.datetime("this_should_remain_datetime")"#),
    );
    check(
        "L644",
        &out.contains(r#"t.datetime("this_is_an_alias_of_datetime")"#),
    );
    check("L645", &out.contains(r#"t.datetime("without_time_zone")"#));
    check("L646", &out.contains(r#"t.timestamp("with_time_zone")"#));
}

#[tokio::test]
async fn schema_dumper__test_schema_dump_with_correct_timestamp_types_via_create_table_and_t_timestamptz(
) {
    if rails_skipped() {
        return;
    }
    let (_m, out) = timestamps_dump(|s| {
        s.create_table("timestamps", |t| {
            t.id();
            t.datetime("default_format");
            t.datetime("without_time_zone");
            t.timestamp_naive("also_without_time_zone");
            t.timestamp("with_time_zone");
        });
    })
    .await;
    check("L797", &out.contains(r#"t.datetime("default_format")"#));
    check("L798", &out.contains(r#"t.datetime("without_time_zone")"#));
    check(
        "L799",
        &out.contains(r#"t.datetime("also_without_time_zone")"#),
    );
    check("L800", &out.contains(r#"t.timestamp("with_time_zone")"#));
}

#[tokio::test]
async fn schema_dumper__test_schema_dump_with_correct_timestamp_types_via_add_column() {
    if rails_skipped() {
        return;
    }
    let (_m, out) = timestamps_dump(|s| {
        s.create_table("timestamps", |t| {
            t.id();
        });
        s.add_column("timestamps", "default_format", |c| {
            c.datetime();
        });
        s.add_column("timestamps", "without_time_zone", |c| {
            c.datetime();
        });
        s.add_column("timestamps", "also_without_time_zone", |c| {
            c.timestamp_naive();
        });
        s.add_column("timestamps", "with_time_zone", |c| {
            c.timestamp();
        });
    })
    .await;
    check("L825", &out.contains(r#"t.datetime("default_format")"#));
    check("L826", &out.contains(r#"t.datetime("without_time_zone")"#));
    check(
        "L827",
        &out.contains(r#"t.datetime("also_without_time_zone")"#),
    );
    check("L828", &out.contains(r#"t.timestamp("with_time_zone")"#));
}

/// `SchemaDumperDefaultsTest`'s `dump_defaults` table.
async fn dump_defaults(infinity: bool) -> (Mig, String) {
    let mut m = Mig::new().await;
    let uuid = if Dialect::current() == Dialect::Postgres {
        "gen_random_uuid()"
    } else {
        "uuid()"
    };
    m.apply(move |s| {
        if infinity {
            s.create_table("infinity_defaults", |t| {
                t.id();
                t.double("float_with_inf_default").default_sql("'Infinity'");
                t.double("float_with_nan_default").default_sql("'NaN'");
                t.datetime("beginning_of_time").default_sql("'-infinity'");
                t.datetime("end_of_time").default_sql("'infinity'");
                t.date("date_with_neg_inf_default")
                    .default_sql("'-infinity'");
                t.date("date_with_pos_inf_default")
                    .default_sql("'infinity'");
            });
        } else {
            s.create_table("dump_defaults", |t| {
                t.id();
                t.string("string_with_default").null().default("Hello!");
                t.date("date_with_default")
                    .null()
                    .default_sql("'2014-06-05'");
                t.datetime("datetime_with_default")
                    .null()
                    .default_sql("'2014-06-05 07:17:04'");
                t.time("time_with_default").null().default_sql("'07:17:04'");
                t.decimal("decimal_with_default", 20, 10)
                    .null()
                    .default_sql("1234567890.0123456789");
                t.text("text_with_default").null().default("John' Doe");
                t.text("uuid").null().default_sql(uuid);
            });
        }
    })
    .await
    .unwrap_or_else(|e| panic!("migrate: {e}"));
    let out = mig_dump(&m, DumpOptions::new()).await;
    (m, out)
}

#[tokio::test]
async fn schema_dumper__test_schema_dump_defaults_with_universally_supported_types() {
    let (_m, out) = dump_defaults(false).await;
    check_match(
        "L970",
        &out,
        r#"t\.string\("string_with_default"\)[^\n]*\.default\("Hello!"\)"#,
    );
    check_match(
        "L971",
        &out,
        r#"t\.date\("date_with_default"\)[^\n]*\.default_sql\("'2014-06-05'"\)"#,
    );
    check_match(
        "L972",
        &out,
        r#"t\.datetime\("datetime_with_default"\)[^\n]*\.default_sql\("'2014-06-05 07:17:04'"\)"#,
    );
    check_match(
        "L973",
        &out,
        r#"t\.time\("time_with_default"\)[^\n]*\.default_sql\("'07:17:04'"\)"#,
    );
    check_match(
        "L974",
        &out,
        r#"t\.decimal\("decimal_with_default", 20, 10\)[^\n]*\.default_sql\("'?1234567890\.0123456789'?"\)"#,
    );
}

#[tokio::test]
async fn schema_dumper__test_schema_dump_with_text_column() {
    let (_m, out) = dump_defaults(false).await;
    check_match(
        "L980",
        &out,
        r#"t\.text\("text_with_default"\)[^\n]*\.default\("John' Doe"\)"#,
    );
    let (key, function) = if Dialect::current() == Dialect::Postgres {
        ("L983", r"gen_random_uuid\(\)")
    } else {
        ("L985", r"uuid\(\)")
    };
    check_match(
        key,
        &out,
        &format!(r#"t\.text\("uuid"\)[^\n]*\.default_sql\("{function}"\)"#),
    );
}

#[tokio::test]
async fn schema_dumper__test_schema_dump_with_column_infinity_default() {
    if rails_skipped() {
        return;
    }
    let (_m, out) = dump_defaults(true).await;
    check_match(
        "L991",
        &out,
        r#"t\.float\("float_with_inf_default"\)[^\n]*\.default_sql\("'Infinity'::double precision"\)"#,
    );
    check_match(
        "L992",
        &out,
        r#"t\.float\("float_with_nan_default"\)[^\n]*\.default_sql\("'NaN'::double precision"\)"#,
    );
    check_match(
        "L993",
        &out,
        r#"t\.datetime\("beginning_of_time"\)[^\n]*\.default_sql\("'-infinity'"\)"#,
    );
    check_match(
        "L994",
        &out,
        r#"t\.datetime\("end_of_time"\)[^\n]*\.default_sql\("'infinity'"\)"#,
    );
    check_match(
        "L995",
        &out,
        r#"t\.date\("date_with_neg_inf_default"\)[^\n]*\.default_sql\("'-infinity'"\)"#,
    );
    check_match(
        "L996",
        &out,
        r#"t\.date\("date_with_pos_inf_default"\)[^\n]*\.default_sql\("'infinity'"\)"#,
    );
}

#[tokio::test]
async fn schema_dumper__test_schema_dump_interval_type() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let out = dump_tables(&cx, &["postgresql_times"]).await;
    // `t.interval` writes the plain column; a scaled one (`interval(6)`) still has
    // no DSL spelling and is added by an `ALTER TABLE`.
    check_match(
        "L390",
        &out,
        r#"t\.interval\("time_interval"\)(?:\.null\(\))?;$"#,
    );
    check_match(
        "L391",
        &out,
        r#"ADD COLUMN \\"scaled_time_interval\\" interval\(6\)(?: NOT NULL)?""#,
    );
}

#[tokio::test]
async fn schema_dumper__test_schema_dump_oid_type() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let out = dump_tables(&cx, &["postgresql_oids"]).await;
    check_match("L396", &out, r#"t\.oid\("obj_id"\)(?:\.null\(\))?;$"#);
}

/// `with_postgresql_datetime_type(:timestamptz)`: `datetime` is the zoned type in this migration
/// and in this dump.
const TIMESTAMPTZ: DatetimeType = DatetimeType::Timestamptz;

#[tokio::test]
async fn schema_dumper__test_schema_dump_with_timestamptz_datetime_format() {
    if rails_skipped() {
        return;
    }
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.datetime_type(TIMESTAMPTZ);
        s.create_table("timestamps", |t| {
            t.id();
            t.datetime("this_should_remain_datetime");
            t.timestamp("this_is_an_alias_of_datetime");
            t.timestamp_naive("without_time_zone");
            t.timestamp("with_time_zone");
        });
    })
    .await
    .unwrap_or_else(|e| panic!("migrate: {e}"));
    let out = mig_dump(
        &m,
        DumpOptions::new()
            .only(&["timestamps"])
            .datetime_type(TIMESTAMPTZ),
    )
    .await;
    check(
        "L672",
        &out.contains(r#"t.datetime("this_should_remain_datetime")"#),
    );
    check(
        "L673",
        &out.contains(r#"t.datetime("this_is_an_alias_of_datetime")"#),
    );
    check(
        "L674",
        &out.contains(r#"t.timestamp_naive("without_time_zone")"#),
    );
    check("L675", &out.contains(r#"t.datetime("with_time_zone")"#));
}

#[tokio::test]
async fn schema_dumper__test_timestamps_schema_dump_before_rails_7() {
    if rails_skipped() {
        return;
    }
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.compat(Compat::V6_1);
        s.create_table("timestamps", |t| {
            t.id();
            t.datetime("this_should_remain_datetime");
            t.timestamp_naive("this_is_an_alias_of_datetime");
            t.timestamp_naive("this_is_also_an_alias_of_datetime");
        });
    })
    .await
    .unwrap_or_else(|e| panic!("migrate: {e}"));
    let out = mig_dump(&m, DumpOptions::new().only(&["timestamps"])).await;
    check(
        "L700",
        &out.contains(r#"t.datetime("this_should_remain_datetime")"#),
    );
    check(
        "L701",
        &out.contains(r#"t.datetime("this_is_an_alias_of_datetime")"#),
    );
    check(
        "L702",
        &out.contains(r#"t.datetime("this_is_also_an_alias_of_datetime")"#),
    );
}

#[tokio::test]
async fn schema_dumper__test_timestamps_schema_dump_before_rails_7_with_timestamptz_setting() {
    if rails_skipped() {
        return;
    }
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.datetime_type(TIMESTAMPTZ);
        s.compat(Compat::V6_1);
        s.create_table("timestamps", |t| {
            t.id();
            t.datetime("this_should_change_to_timestamp");
            t.timestamp_naive("this_should_stay_as_timestamp");
            t.timestamp_naive("this_should_also_stay_as_timestamp");
        });
    })
    .await
    .unwrap_or_else(|e| panic!("migrate: {e}"));
    let out = mig_dump(
        &m,
        DumpOptions::new()
            .only(&["timestamps"])
            .datetime_type(TIMESTAMPTZ),
    )
    .await;
    check(
        "L734",
        &out.contains(r#"t.timestamp_naive("this_should_change_to_timestamp")"#),
    );
    check(
        "L735",
        &out.contains(r#"t.timestamp_naive("this_should_stay_as_timestamp")"#),
    );
    check(
        "L736",
        &out.contains(r#"t.timestamp_naive("this_should_also_stay_as_timestamp")"#),
    );
}

#[tokio::test]
async fn schema_dumper__test_schema_dump_when_changing_datetime_type_for_an_existing_app() {
    if rails_skipped() {
        return;
    }
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table("timestamps", |t| {
            t.id();
            t.datetime("default_format");
            t.timestamp_naive("without_time_zone");
            t.timestamp("with_time_zone");
        });
    })
    .await
    .unwrap_or_else(|e| panic!("migrate: {e}"));
    let out = mig_dump(&m, DumpOptions::new().only(&["timestamps"])).await;
    check("L761", &out.contains(r#"t.datetime("default_format")"#));
    check("L762", &out.contains(r#"t.datetime("without_time_zone")"#));
    check("L763", &out.contains(r#"t.timestamp("with_time_zone")"#));
    let out = mig_dump(
        &m,
        DumpOptions::new()
            .only(&["timestamps"])
            .datetime_type(TIMESTAMPTZ),
    )
    .await;
    check(
        "L769",
        &out.contains(r#"t.timestamp_naive("default_format")"#),
    );
    check(
        "L770",
        &out.contains(r#"t.timestamp_naive("without_time_zone")"#),
    );
    check("L771", &out.contains(r#"t.datetime("with_time_zone")"#));
}

#[tokio::test]
async fn schema_dumper__test_schema_dump_with_correct_timestamp_types_via_add_column_before_rails_7(
) {
    if rails_skipped() {
        return;
    }
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.compat(Compat::V6_1);
        s.create_table("timestamps", |t| {
            t.id();
        });
        s.add_column("timestamps", "default_format", |c| {
            c.datetime();
        });
        s.add_column("timestamps", "without_time_zone", |c| {
            c.datetime();
        });
        s.add_column("timestamps", "also_without_time_zone", |c| {
            c.timestamp_naive();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("migrate: {e}"));
    let out = mig_dump(&m, DumpOptions::new().only(&["timestamps"])).await;
    check("L852", &out.contains(r#"t.datetime("default_format")"#));
    check("L853", &out.contains(r#"t.datetime("without_time_zone")"#));
    check(
        "L854",
        &out.contains(r#"t.datetime("also_without_time_zone")"#),
    );
}

/// `add_column .., :datetime` and `.., "datetime"` (a type spelled as a string) are one call
/// in loco-orm: the type is a method, not a name.
async fn legacy_add_columns_with_setting() -> (Mig, String) {
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.datetime_type(TIMESTAMPTZ);
        s.compat(Compat::V6_1);
        s.create_table("timestamps", |t| {
            t.id();
        });
        s.add_column("timestamps", "this_should_change_to_timestamp", |c| {
            c.datetime();
        });
        s.add_column("timestamps", "this_should_stay_as_timestamp", |c| {
            c.timestamp_naive();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("migrate: {e}"));
    let out = mig_dump(
        &m,
        DumpOptions::new()
            .only(&["timestamps"])
            .datetime_type(TIMESTAMPTZ),
    )
    .await;
    (m, out)
}

#[tokio::test]
async fn schema_dumper__test_schema_dump_with_correct_timestamp_types_via_add_column_before_rails_7_with_timestamptz_setting(
) {
    if rails_skipped() {
        return;
    }
    let (_m, out) = legacy_add_columns_with_setting().await;
    check(
        "L885",
        &out.contains(r#"t.timestamp_naive("this_should_change_to_timestamp")"#),
    );
    check(
        "L886",
        &out.contains(r#"t.timestamp_naive("this_should_stay_as_timestamp")"#),
    );
}

#[tokio::test]
async fn schema_dumper__test_schema_dump_with_correct_timestamp_types_via_add_column_with_type_as_string(
) {
    if rails_skipped() {
        return;
    }
    let (_m, out) = legacy_add_columns_with_setting().await;
    check(
        "L918",
        &out.contains(r#"t.timestamp_naive("this_should_change_to_timestamp")"#),
    );
    check(
        "L919",
        &out.contains(r#"t.timestamp_naive("this_should_stay_as_timestamp")"#),
    );
}

/// `dump_table_schema "authors"`, the way Rails writes it: every table is `force: :cascade`.
#[tokio::test]
async fn schema_dumper__test_schema_dump_uses_force_cascade_on_create_table() {
    let cx = Cx::new(&[]).await;
    let out = dump_all(&cx, DumpOptions::new().only(&["authors"]).force_cascade()).await;
    check_match("L61", &out, r#"create_table_force_cascade\("authors","#);
}

/// `column_definition_lines`: the column lines of each `create_table` block of the standard dump.
async fn column_definition_lines(cx: &Cx) -> Vec<Vec<String>> {
    let out = dump_all(cx, DumpOptions::new()).await;
    let mut sets: Vec<Vec<String>> = Vec::new();
    let mut open = false;
    for line in out.lines() {
        if line.trim_start().starts_with("s.create_table") {
            sets.push(Vec::new());
            open = true;
        } else if open && line.trim() == "});" {
            open = false;
        } else if open && let Some(set) = sets.last_mut() {
            set.push(line.to_owned());
        }
    }
    sets
}

/// Rails asserts once per `create_table`; the conformance schema has a few tables more, so one
/// answer is given for all of them.
#[tokio::test]
async fn schema_dumper__test_types_no_line_up() {
    let cx = Cx::new(&[]).await;
    let types = regex::Regex::new(r"\bt\.\w+\s{2,}").unwrap();
    let sets = column_definition_lines(&cx).await;
    if sets.iter().filter(|set| !set.is_empty()).count() < 200 {
        panic!("only {} tables with columns were read", sets.len());
    }
    check("L94", &sets.iter().flatten().all(|c| !types.is_match(c)));
}

/// `assert_no_line_up(lines, pattern)`: no line has `pattern` after padding.
#[tokio::test]
async fn schema_dumper__test_arguments_no_line_up() {
    let cx = Cx::new(&[]).await;
    let sets = column_definition_lines(&cx).await;
    // `default: `, `limit: `, `null: ` are the `.default(`, `.limit(` and `.null(` calls. Which
    // tables have such a line differs (`.null()` is the opposite of `null: false`), so each
    // pattern is asked of all tables at once.
    for (n, call) in [".default", ".limit(", ".null("].into_iter().enumerate() {
        let found: Vec<(&str, usize)> = sets
            .iter()
            .flatten()
            .filter_map(|line| line.find(call).map(|at| (line.as_str(), at)))
            .collect();
        if found.is_empty() {
            panic!("no line with {call}");
        }
        check(
            &format!("L80#{n}"),
            &found.iter().all(|(line, at)| !line[..*at].ends_with(' ')),
        );
    }
}
