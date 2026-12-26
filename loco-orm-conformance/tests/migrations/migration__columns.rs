//! `migration/columns_test.rb`.
//!
//! The migration helper's setup creates `test_models` (`Mig::test_models`); each
//! Rails `connection.<op>` is one applied step on the scratch database, and
//! `connection.columns` / `indexes` are raw catalog reads (`catalog.rs`).
use loco_orm::migrate::{DefaultValue, Schema};
use loco_orm::reflect::Reflect;
use loco_orm_conformance::catalog::{Catalog, Column};
use loco_orm_conformance::mig::{rails_column, Mig};
use loco_orm_conformance::oracle::{Dialect as OracleDialect, Dialect as TestDialect, unchecked};
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn migration__columns__test_rename_column_preserves_default_value_not_null() {
    let mut m = Mig::new().await;
    m.test_models().await;
    // `add_column "test_models", "salary", :integer, default: 70000` (nullable).
    m.apply(|s| {
        s.add_column("test_models", "salary", |c| {
            c.integer().null().default(70_000);
        });
    })
    .await
    .unwrap_or_else(|e| panic!("add_column: {e}"));
    let before = m.catalog().column("test_models", "salary").await;
    check("L58", &before.and_then(|c| c.default));

    m.apply(|s| s.rename_column("test_models", "salary", "annual_salary"))
        .await
        .unwrap_or_else(|e| panic!("rename_column: {e}"));
    // `assert_includes TestModel.column_names, "annual_salary"`: Rails records the
    // collection; the port checks the column list it was taken from.
    let names = m.catalog().column_names("test_models").await;
    check("L62", &names);
    let after = m.catalog().column("test_models", "annual_salary").await;
    check("L64", &after.and_then(|c| c.default));
}

#[tokio::test]
async fn migration__columns__test_remove_column_with_index() {
    let mut m = Mig::new().await;
    m.test_models().await;
    m.apply(|s| {
        s.add_column("test_models", "hat_name", |c| {
            c.string().null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("add_column: {e}"));
    m.apply(|s| {
        s.add_index("test_models", "hat_name");
    })
    .await
    .unwrap_or_else(|e| panic!("add_index: {e}"));
    check("L131", &m.catalog().indexes("test_models").await.len());
    // `remove_column` drops the column's index with it.
    m.apply(|s| s.remove_column("test_models", "hat_name"))
        .await
        .unwrap_or_else(|e| panic!("remove_column: {e}"));
    check("L133", &m.catalog().indexes("test_models").await.len());
}

// ---------------------------------------------------------------------------
// Ports of the remaining runtime rows.
// ---------------------------------------------------------------------------

/// `connection.columns(table).find { |c| c.name == name }`.
async fn col(m: &mut Mig, table: &str, name: &str) -> Option<Column> {
    m.catalog().column(table, name).await
}

/// The whole column the block found, as recorded.
async fn recorded(m: &Mig, found: Option<Column>) -> Option<serde_json::Value> {
    let found = found?;
    let all = m.db().schema().columns("test_models").await.unwrap();
    let c = all.iter().find(|c| c.name == found.name)?;
    Some(rails_column(m.dialect(), c))
}

/// Apply one step, failing the test when the migration itself fails.
async fn step(m: &mut Mig, what: &str, f: impl Fn(&mut Schema) + Send + Sync + 'static) {
    m.apply(f).await.unwrap_or_else(|e| panic!("{what}: {e}"));
}

/// `TestModel` as each test needs it: the table is another one after every step, so each set of
/// columns is a struct of its own (`TestModel.reset_column_information`).
#[model(table_name = "test_models")]
struct WithGirlfriend {
    id: Id<WithGirlfriend>,
    girlfriend: Option<String>,
}

#[model(table_name = "test_models")]
struct WithExgirlfriend {
    id: Id<WithExgirlfriend>,
    exgirlfriend: Option<String>,
}

#[model(table_name = "test_models")]
struct WithFirstName {
    id: Id<WithFirstName>,
    first_name: Option<String>,
}

#[model(table_name = "test_models")]
struct WithNickName {
    id: Id<WithNickName>,
    nick_name: Option<String>,
}

#[model(table_name = "test_models")]
struct WithContributor {
    id: Id<WithContributor>,
    contributor: Option<bool>,
}

#[model(table_name = "test_models")]
struct WithAdministrator {
    id: Id<WithAdministrator>,
    administrator: Option<bool>,
}

/// `TestModel.create first_name: "foo"`.
async fn create_foo(m: &Mig) {
    WithFirstName::new()
        .set(WithFirstName::first_name, "foo")
        .create()
        .on(m.db())
        .await
        .unwrap_or_else(|e| panic!("TestModel.create: {e}"));
}

/// `TestModel.all.map(&:nick_name)`.
async fn nick_names(m: &Mig) -> Vec<Option<String>> {
    WithNickName::all()
        .on(m.db())
        .await
        .unwrap_or_else(|e| panic!("TestModel.all: {e}"))
        .into_iter()
        .map(|t| t.nick_name)
        .collect()
}

/// `TestModel.new.first_name`: a record that sets nothing gets the column default, which loco-orm
/// reads from the stored row; so do the two functions below.
async fn new_first_name(m: &Mig) -> Option<String> {
    let new = WithFirstName::new().create().on(m.db()).await;
    new.unwrap_or_else(|e| panic!("TestModel: {e}")).first_name
}

/// `TestModel.new.contributor`.
async fn new_contributor(m: &Mig) -> Option<bool> {
    let new = WithContributor::new().create().on(m.db()).await;
    new.unwrap_or_else(|e| panic!("TestModel: {e}")).contributor
}

/// `TestModel.new.administrator`.
async fn new_administrator(m: &Mig) -> Option<bool> {
    let new = WithAdministrator::new().create().on(m.db()).await;
    new.unwrap_or_else(|e| panic!("TestModel: {e}"))
        .administrator
}

/// `connection.indexes(table).map(&:name)`.
async fn index_names(m: &mut Mig, table: &str) -> Vec<String> {
    m.catalog()
        .indexes(table)
        .await
        .into_iter()
        .map(|i| i.name)
        .collect()
}

/// `connection.primary_key(table)`.
async fn primary_key(m: &mut Mig, table: &str) -> Option<String> {
    match m.catalog() {
        Catalog::Sqlite(c) => sqlx::query_scalar::<_, String>(
            "SELECT name FROM pragma_table_info(?) WHERE pk > 0 ORDER BY pk",
        )
        .bind(table)
        .fetch_optional(c)
        .await
        .unwrap_or_else(|e| panic!("primary_key: {e}")),
        Catalog::Postgres(c) => sqlx::query_scalar::<_, String>(
            "SELECT a.attname::text FROM pg_index i JOIN pg_attribute a \
             ON a.attrelid = i.indrelid AND a.attnum = ANY(i.indkey) \
             WHERE i.indrelid = $1::regclass AND i.indisprimary",
        )
        .bind(table)
        .fetch_optional(c)
        .await
        .unwrap_or_else(|e| panic!("primary_key: {e}")),
    }
}

/// `TestModel.columns_hash[name].default_function` on SQLite: `DbColumn::default_function` knows
/// PostgreSQL's functions only, so the text of the default expression.
async fn default_function(m: &Mig, table: &str, name: &str) -> Option<String> {
    m.db()
        .schema()
        .column(table, name)
        .await
        .unwrap_or_else(|e| panic!("column: {e}"))
        .and_then(|c| c.default_expression().map(str::to_owned))
}

/// `add_column "test_models", name, :string` (nullable, as Rails').
async fn add_string(m: &mut Mig, name: &'static str) {
    step(m, "add_column", move |s| {
        s.add_column("test_models", name, |c| {
            c.string().null();
        });
    })
    .await;
}

#[tokio::test]
async fn migration__columns__test_add_rename() {
    let mut m = Mig::new().await;
    m.test_models().await;
    add_string(&mut m, "girlfriend").await;
    WithGirlfriend::new()
        .set(WithGirlfriend::girlfriend, "bobette")
        .create()
        .on(m.db())
        .await
        .unwrap_or_else(|e| panic!("TestModel.create: {e}"));
    step(&mut m, "rename_column", |s| {
        s.rename_column("test_models", "girlfriend", "exgirlfriend");
    })
    .await;
    let bob = WithExgirlfriend::query()
        .order(WithExgirlfriend::id.asc())
        .first()
        .on(m.db())
        .await
        .unwrap_or_else(|e| panic!("TestModel.first: {e}"));
    check("L25", &bob.map(|b| b.exgirlfriend));
}

#[tokio::test]
async fn migration__columns__test_rename_column_using_symbol_arguments() {
    let mut m = Mig::new().await;
    m.test_models().await;
    add_string(&mut m, "first_name").await;
    create_foo(&m).await;
    step(&mut m, "rename_column", |s| {
        s.rename_column("test_models", "first_name", "nick_name");
    })
    .await;
    // `assert_includes TestModel.column_names, "nick_name"`: Rails records the
    // collection; the port checks the column list it was taken from.
    check("L37", &m.catalog().column_names("test_models").await);
    check("L38", &nick_names(&m).await);
}

#[tokio::test]
async fn migration__columns__test_rename_nonexistent_column() {
    let mut m = Mig::new().await;
    m.test_models().await;
    let r = m
        .apply(|s| s.rename_column("test_models", "nonexistent", "should_fail"))
        .await;
    check_err("L84", &r);
}

#[tokio::test]
async fn migration__columns__test_rename_column_with_sql_reserved_word() {
    let mut m = Mig::new().await;
    m.test_models().await;
    add_string(&mut m, "first_name").await;
    step(&mut m, "rename_column", |s| {
        s.rename_column("test_models", "first_name", "group");
    })
    .await;
    check("L93", &m.catalog().column_names("test_models").await);
}

#[tokio::test]
async fn migration__columns__test_rename_column_does_not_rename_custom_named_index() {
    let mut m = Mig::new().await;
    m.test_models().await;
    add_string(&mut m, "hat_name").await;
    step(&mut m, "add_index", |s| {
        s.add_index("test_models", "hat_name").name("idx_hat_name");
    })
    .await;
    check("L122", &m.catalog().indexes("test_models").await.len());
    step(&mut m, "rename_column", |s| {
        s.rename_column("test_models", "hat_name", "name");
    })
    .await;
    check("L124", &index_names(&mut m, "test_models").await);
}

#[tokio::test]
async fn migration__columns__test_change_type_of_not_null_column() {
    let mut m = Mig::new().await;
    m.test_models().await;
    for _ in 0..2 {
        step(&mut m, "change_column", |s| {
            s.change_column("test_models", "updated_at", |c| {
                c.datetime().not_null();
            });
        })
        .await;
    }
    let updated_at = col(&mut m, "test_models", "updated_at").await;
    check("L162", &updated_at.map(|c| c.null));
}

#[tokio::test]
async fn migration__columns__test_change_column_nullability() {
    let mut m = Mig::new().await;
    m.test_models().await;
    step(&mut m, "add_column", |s| {
        s.add_column("test_models", "funny", |c| {
            c.boolean().null();
        });
    })
    .await;
    let funny = col(&mut m, "test_models", "funny").await;
    check("L169", &funny.map(|c| c.null));

    step(&mut m, "change_column", |s| {
        s.change_column("test_models", "funny", |c| {
            c.boolean().not_null().default(true);
        });
    })
    .await;
    let funny = col(&mut m, "test_models", "funny").await;
    check("L174", &funny.map(|c| c.null));

    step(&mut m, "change_column", |s| {
        s.change_column("test_models", "funny", |c| {
            c.boolean().null();
        });
    })
    .await;
    let funny = col(&mut m, "test_models", "funny").await;
    check("L178", &funny.map(|c| c.null));
}

/// Whether `ty` is a string type (`c.type == :string`).
fn is_string(ty: &str) -> bool {
    let ty = ty.to_ascii_lowercase();
    ty.contains("char") || ty.contains("text")
}

#[tokio::test]
async fn migration__columns__test_change_column() {
    let mut m = Mig::new().await;
    m.test_models().await;
    step(&mut m, "add_column", |s| {
        s.add_column("test_models", "age", |c| {
            c.integer().null();
        });
        s.add_column("test_models", "approved", |c| {
            c.boolean().null().default(true);
        });
    })
    .await;

    let age = col(&mut m, "test_models", "age").await;
    // `assert old_columns.find { |c| c.name == "age" && c.type == :integer }`
    let found = age.filter(|c| c.sql_type.eq_ignore_ascii_case("integer"));
    check("L187", &recorded(&m, found).await);

    step(&mut m, "change_column", |s| {
        s.change_column("test_models", "age", |c| {
            c.string().null();
        });
    })
    .await;
    let age = col(&mut m, "test_models", "age").await;
    // `assert_not new_columns.find { ... :integer }` records the nil it found.
    let integer = age
        .clone()
        .filter(|c| c.sql_type.eq_ignore_ascii_case("integer"));
    check("L193", &integer.map(|c| c.name));
    let string = age.filter(|c| is_string(&c.sql_type));
    check("L194", &recorded(&m, string).await);

    let approved = col(&mut m, "test_models", "approved").await;
    let true_boolean = approved.filter(|c| c.default_bool() == Some(true));
    check("L197", &recorded(&m, true_boolean).await);

    step(&mut m, "change_column", |s| {
        s.change_column("test_models", "approved", |c| {
            c.boolean().null().default(false);
        });
    })
    .await;
    let approved = col(&mut m, "test_models", "approved").await;
    let still_true = approved.clone().filter(|c| c.default_bool() == Some(true));
    check("L205", &still_true.map(|c| c.name));
    let now_false = approved.filter(|c| c.default_bool() == Some(false));
    check("L209", &recorded(&m, now_false).await);
}

#[tokio::test]
async fn migration__columns__test_change_column_with_nil_default() {
    let mut m = Mig::new().await;
    m.test_models().await;
    step(&mut m, "add_column", |s| {
        s.add_column("test_models", "contributor", |c| {
            c.boolean().null().default(true);
        });
    })
    .await;
    // `assert_predicate TestModel.new, :contributor?`
    check("L218", &(new_contributor(&m).await == Some(true)));

    step(&mut m, "change_column", |s| {
        s.change_column("test_models", "contributor", |c| {
            // `default: nil` drops the default (no `default:` keeps it).
            c.boolean().default(DefaultValue::none());
        });
    })
    .await;
    // `assert_not_predicate`: the assertion holds when the attribute is not true.
    let contributor = new_contributor(&m).await;
    check("L222", &(contributor != Some(true)));
    check("L223", &contributor);
}

#[tokio::test]
async fn migration__columns__test_change_column_to_drop_default_with_null_false() {
    let mut m = Mig::new().await;
    m.test_models().await;
    step(&mut m, "add_column", |s| {
        s.add_column("test_models", "contributor", |c| {
            c.boolean().default(true);
        });
    })
    .await;
    check("L228", &(new_contributor(&m).await == Some(true)));

    step(&mut m, "change_column", |s| {
        s.change_column("test_models", "contributor", |c| {
            // `default: nil, null: false`
            c.boolean().not_null().default(DefaultValue::none());
        });
    })
    .await;
    // No row can be stored without the value any more, so the attribute of `TestModel.new` is
    // the column default itself.
    let contributor = col(&mut m, "test_models", "contributor").await;
    check(
        "L232",
        &contributor
            .as_ref()
            .is_some_and(|c| c.default_bool() != Some(true)),
    );
    check("L233", &contributor.and_then(|c| c.default));
}

#[tokio::test]
async fn migration__columns__test_change_column_with_new_default() {
    let mut m = Mig::new().await;
    m.test_models().await;
    step(&mut m, "add_column", |s| {
        s.add_column("test_models", "administrator", |c| {
            c.boolean().null().default(true);
        });
    })
    .await;
    check("L238", &(new_administrator(&m).await == Some(true)));

    step(&mut m, "change_column", |s| {
        s.change_column("test_models", "administrator", |c| {
            c.boolean().default(false);
        });
    })
    .await;
    check("L242", &(new_administrator(&m).await != Some(true)));
}

#[tokio::test]
async fn migration__columns__test_change_column_with_custom_index_name() {
    let mut m = Mig::new().await;
    m.test_models().await;
    add_string(&mut m, "category").await;
    step(&mut m, "add_index", |s| {
        s.add_index("test_models", "category")
            .name("test_models_categories_idx");
    })
    .await;
    check("L249", &index_names(&mut m, "test_models").await);
    step(&mut m, "change_column", |s| {
        s.change_column("test_models", "category", |c| {
            c.string().not_null().default("article");
        });
    })
    .await;
    check("L252", &index_names(&mut m, "test_models").await);
}

#[tokio::test]
async fn migration__columns__test_change_column_default() {
    let mut m = Mig::new().await;
    m.test_models().await;
    add_string(&mut m, "first_name").await;
    step(&mut m, "change_default", |s| {
        s.change_column_default_to("test_models", "first_name", "Tester");
    })
    .await;
    check("L270", &new_first_name(&m).await);
}

#[tokio::test]
async fn migration__columns__test_change_column_default_to_null() {
    let mut m = Mig::new().await;
    m.test_models().await;
    add_string(&mut m, "first_name").await;
    step(&mut m, "change_default", |s| {
        s.change_column_default_to("test_models", "first_name", DefaultValue::none());
    })
    .await;
    check("L277", &new_first_name(&m).await);
}

#[tokio::test]
async fn migration__columns__test_change_column_default_to_null_with_not_null() {
    let mut m = Mig::new().await;
    m.test_models().await;
    step(&mut m, "add_column", |s| {
        s.add_column("test_models", "first_name", |c| {
            c.string();
        });
        s.add_column("test_models", "age", |c| {
            c.integer();
        });
    })
    .await;
    // No row can be stored without the two values, so an attribute of `TestModel.new` is the
    // column default itself.
    step(&mut m, "change_default", |s| {
        s.change_column_default_to("test_models", "first_name", DefaultValue::none());
    })
    .await;
    let first_name = col(&mut m, "test_models", "first_name").await;
    check("L286", &first_name.and_then(|c| c.default));
    step(&mut m, "change_default", |s| {
        s.change_column_default_to("test_models", "age", DefaultValue::none());
    })
    .await;
    let age = col(&mut m, "test_models", "age").await;
    check("L290", &age.and_then(|c| c.default));
}

#[tokio::test]
async fn migration__columns__test_change_column_default_with_from_and_to() {
    let mut m = Mig::new().await;
    m.test_models().await;
    add_string(&mut m, "first_name").await;
    step(&mut m, "change_default", |s| {
        s.change_column_default("test_models", "first_name", DefaultValue::none(), "Tester");
    })
    .await;
    check("L297", &new_first_name(&m).await);
}

#[tokio::test]
async fn migration__columns__test_change_column_default_preserves_existing_column_default_function()
{
    if rails_skipped() {
        return;
    }
    let mut m = Mig::new().await;
    m.test_models().await;
    step(&mut m, "change_default", |s| {
        s.change_column_default_to(
            "test_models",
            "created_at",
            DefaultValue::sql("CURRENT_TIMESTAMP"),
        );
    })
    .await;
    check(
        "L305",
        &default_function(&m, "test_models", "created_at").await,
    );

    step(&mut m, "add_column", |s| {
        s.add_column("test_models", "edited_at", |c| {
            c.datetime().null();
        });
    })
    .await;
    step(&mut m, "change_default", |s| {
        s.change_column_default_to(
            "test_models",
            "edited_at",
            DefaultValue::sql("CURRENT_TIMESTAMP"),
        );
    })
    .await;
    check(
        "L310",
        &default_function(&m, "test_models", "created_at").await,
    );
    check(
        "L311",
        &default_function(&m, "test_models", "edited_at").await,
    );
}

#[tokio::test]
async fn migration__columns__test_change_column_default_supports_default_function_with_concatenation_operator(
) {
    if rails_skipped() {
        return;
    }
    if known_gap(OracleDialect::Sqlite, "concatenated-default-read") {
        return;
    }
    let mut m = Mig::new().await;
    m.test_models().await;
    add_string(&mut m, "ruby_on_rails").await;
    step(&mut m, "change_default", |s| {
        s.change_column_default_to(
            "test_models",
            "ruby_on_rails",
            DefaultValue::sql("('Ruby ' || 'on ' || 'Rails')"),
        );
    })
    .await;
    check(
        "L320",
        &default_function(&m, "test_models", "ruby_on_rails").await,
    );
}

#[tokio::test]
async fn migration__columns__test_change_column_null_false() {
    let mut m = Mig::new().await;
    m.test_models().await;
    add_string(&mut m, "first_name").await;
    step(&mut m, "change_null", |s| {
        s.change_column_null("test_models", "first_name", false);
    })
    .await;
    let r = WithFirstName::new()
        .set(WithFirstName::first_name, None::<String>)
        .create()
        .on(m.db())
        .await;
    check_err("L327", &r);
}

#[tokio::test]
async fn migration__columns__test_change_column_null_true() {
    let mut m = Mig::new().await;
    m.test_models().await;
    add_string(&mut m, "first_name").await;
    step(&mut m, "change_null", |s| {
        s.change_column_null("test_models", "first_name", true);
    })
    .await;
    let before = WithFirstName::count().on(m.db()).await.unwrap();
    WithFirstName::new()
        .set(WithFirstName::first_name, None::<String>)
        .create()
        .on(m.db())
        .await
        .unwrap_or_else(|e| panic!("TestModel.create!: {e}"));
    let after = WithFirstName::count().on(m.db()).await.unwrap();
    check("L336", &(after - before));
}

#[tokio::test]
async fn migration__columns__test_removing_and_renaming_column_preserves_custom_primary_key() {
    let mut m = Mig::new().await;
    step(&mut m, "create_table", |s| {
        s.create_table("my_table", |t| {
            t.bigint("my_table_id");
            t.primary_key("my_table_id");
            t.integer("col_one").null();
            t.string("col_two").limit(128);
        });
    })
    .await;
    step(&mut m, "remove_column", |s| {
        s.remove_column("my_table", "col_two");
    })
    .await;
    step(&mut m, "rename_column", |s| {
        s.rename_column("my_table", "col_one", "col_three");
    })
    .await;
    check("L376", &primary_key(&mut m, "my_table").await);
}

#[tokio::test]
async fn migration__columns__test_column_with_index() {
    let mut m = Mig::new().await;
    step(&mut m, "create_table", |s| {
        s.create_table("my_table", |t| {
            t.id();
            t.string("item_number").null().index();
        });
    })
    .await;
    // `index_exists?("my_table", :item_number, name: :index_my_table_on_item_number)`.
    let index = m
        .db()
        .schema()
        .index_named("my_table", "index_my_table_on_item_number")
        .await
        .unwrap_or_else(|e| panic!("indexes: {e}"));
    check("L386", &index.is_some_and(|i| i.columns == ["item_number"]));
}

#[tokio::test]
async fn migration__columns__test_rename_column() {
    let mut m = Mig::new().await;
    m.test_models().await;
    add_string(&mut m, "first_name").await;
    create_foo(&m).await;
    step(&mut m, "rename_column", |s| {
        s.rename_column("test_models", "first_name", "nick_name");
    })
    .await;
    // `assert_includes TestModel.column_names, "nick_name"`: the collection it was
    // taken from.
    check("L50", &m.catalog().column_names("test_models").await);
    check("L51", &nick_names(&m).await);
}

#[tokio::test]
async fn migration__columns__test_rename_column_with_an_index() {
    let mut m = Mig::new().await;
    m.test_models().await;
    add_string(&mut m, "hat_name").await;
    step(&mut m, "add_index", |s| {
        s.add_index("test_models", "hat_name");
    })
    .await;
    check("L100", &index_names(&mut m, "test_models").await.len());
    step(&mut m, "rename_column", |s| {
        s.rename_column("test_models", "hat_name", "name");
    })
    .await;
    check("L103", &index_names(&mut m, "test_models").await);
}

/// `hat_size`, `hat_style` and a unique index on `(hat_style, hat_size)`.
async fn hat_index(m: &mut Mig) {
    step(m, "hat columns", |s| {
        s.add_column("test_models", "hat_size", |c| {
            c.integer().null();
        });
        s.add_column("test_models", "hat_style", |c| {
            c.string().null().limit(100);
        });
        s.add_index("test_models", ["hat_style", "hat_size"])
            .unique();
    })
    .await;
}

#[tokio::test]
async fn migration__columns__test_rename_column_with_multi_column_index() {
    let mut m = Mig::new().await;
    m.test_models().await;
    hat_index(&mut m).await;
    step(&mut m, "rename_column", |s| {
        s.rename_column("test_models", "hat_size", "size");
    })
    .await;
    check("L112", &index_names(&mut m, "test_models").await);
    step(&mut m, "rename_column", |s| {
        s.rename_column("test_models", "hat_style", "style");
    })
    .await;
    check("L115", &index_names(&mut m, "test_models").await);
}

#[tokio::test]
async fn migration__columns__test_remove_column_with_multi_column_index() {
    // The SQLite behaviour (index kept on the columns left, Rails sqlite3_adapter.rb:683-705) is
    // built by unit XD, D1835; PostgreSQL drops the index (L151), SQLite keeps it (L153).
    let mut m = Mig::new().await;
    m.test_models().await;
    hat_index(&mut m).await;
    check("L145", &index_names(&mut m, "test_models").await.len());
    step(&mut m, "remove_column", |s| {
        s.remove_column("test_models", "hat_size");
    })
    .await;
    // `if current_adapter?(:PostgreSQLAdapter)` (L151) the index goes with the column; any other
    // adapter (L153) keeps `index_test_models_on_hat_style_and_hat_size`.
    let key = match loco_orm_conformance::oracle::Dialect::current() {
        loco_orm_conformance::oracle::Dialect::Postgres => "L151",
        loco_orm_conformance::oracle::Dialect::Sqlite => "L153",
    };
    check(key, &index_names(&mut m, "test_models").await);
}

#[tokio::test]
async fn migration__columns__test_change_column_with_long_index_name() {
    let mut m = Mig::new().await;
    m.test_models().await;
    // `connection.index_name_length`.
    let limit = loco_orm::migrate::identifier_limit(m.db().dialect());
    let prefix = "test_models_";
    let name = format!("{prefix}{}", "x".repeat(limit - prefix.len()));
    add_string(&mut m, "category").await;
    step(&mut m, "add_index", move |s| {
        s.add_index("test_models", "category").name(&name);
    })
    .await;
    step(&mut m, "change_column", |s| {
        s.change_column("test_models", "category", |c| {
            c.string().not_null().default("article");
        });
    })
    .await;
    check("L263", &index_names(&mut m, "test_models").await);
}

// ---- one statement for several columns (D229) -------------------------------------------

/// `assert_queries_count` around one change of a table. SQLite copies the table, and Rails counts the statements of
/// its own copy; loco-orm's copy is another algorithm on purpose (D560), so its count is left out there.
fn check_statement_count(key: &str, counts: &[u32]) {
    match TestDialect::current() {
        TestDialect::Sqlite => unchecked(
            key,
            &["assert_queries_count"],
            "the count is that of Rails' own SQLite table copy (D560)",
        ),
        _ => check(key, &counts.iter().sum::<u32>()),
    }
}

#[tokio::test]
async fn migration__columns__test_remove_columns_single_statement() {
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table("my_table", |t| {
            t.id();
            t.integer("col_one").null();
            t.integer("col_two").null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create_table: {e}"));
    // `remove_columns("my_table", "col_one", "col_two")`: one block, one statement.
    let counts = m
        .apply_counted(|s| {
            s.change_table_bulk("my_table", |t| {
                t.remove("col_one");
                t.remove("col_two");
            });
        })
        .await
        .unwrap_or_else(|e| panic!("remove_columns: {e}"));
    check_statement_count("L425", &counts);
    check("L430", &m.catalog().column_names("my_table").await);
}

#[tokio::test]
async fn migration__columns__test_add_timestamps_single_statement() {
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table("my_table", |t| {
            t.id();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create_table: {e}"));
    let counts = m
        .apply_counted(|s| s.add_timestamps("my_table"))
        .await
        .unwrap_or_else(|e| panic!("add_timestamps: {e}"));
    check_statement_count("L442", &counts);
    check("L447", &m.catalog().column_names("my_table").await);
}
