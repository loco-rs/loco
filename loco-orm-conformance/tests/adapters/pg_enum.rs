//! `adapters/postgresql/enum_test.rb`, six `deferred(oracle-trace)` rows (D3015): a native enum
//! column reflects as `mood`, defaults and maps its labels, casts typed values and keeps NULL.
use super::xm_pg_support::captured_warnings;
use loco_orm::migrate::reflect::DbDefault;
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::types::DbEnum;
use loco_orm_conformance::mig::{Mig, Sym};
use loco_orm_conformance::oracle::{check_held, check_passes, rails_skipped};
use loco_orm_conformance::prelude::*;

/// Rails `enum :current_mood, { sad: "sad", okay: "ok", happy: "happy" }` on the type `mood`.
#[db_enum(native = "mood")]
pub enum Mood {
    #[stored("sad")]
    Sad,
    #[stored("ok")]
    Okay,
    #[stored("happy")]
    Happy,
}

#[model(table_name = "postgresql_enums")]
pub struct PostgresqlEnum {
    pub id: Id<PostgresqlEnum>,
    pub current_mood: Option<Mood>,
}

/// `PostgresqlEnum` once `good_mood` is added.
#[model(table_name = "postgresql_enums")]
pub struct PostgresqlGoodEnum {
    pub id: Id<PostgresqlGoodEnum>,
    pub good_mood: Option<Mood>,
}

/// `setup`: `create_enum("mood", ..)` and the table.
async fn setup(cx: &Cx) {
    for s in [
        "CREATE TYPE mood AS ENUM ('sad', 'ok', 'happy')",
        "CREATE TABLE postgresql_enums (id bigserial PRIMARY KEY, current_mood mood)",
    ] {
        raw::execute(s).run().on(cx.db()).await.unwrap();
    }
}

/// The Rails name of a variant (`okay`), as `enum` keys read back.
#[allow(
    clippy::ref_option,
    clippy::trivially_copy_pass_by_ref,
    reason = "the helper is called with `&row.column` at every call site; `Option<&T>` would need `.as_ref()` at each; called with `&row.column` at every call site"
)]
fn key(m: &Option<Mood>) -> Option<String> {
    m.as_ref().map(|v| format!("{v:?}").to_lowercase())
}

#[tokio::test]
async fn adapters__postgresql__enum__test_column() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    setup(&cx).await;
    let cols = cx.db().schema().columns("postgresql_enums").await.unwrap();
    let c = cols.iter().find(|c| c.name == "current_mood").unwrap();
    let enums = cx.db().schema().enums().await.unwrap();
    let logical = if enums.iter().any(|e| e.name == c.sql_type) {
        "enum"
    } else {
        "other"
    };
    check("L41", &Sym::new(logical));
    check("L42", &c.sql_type);
    check("L43", &!c.array);
    check_held(
        "L46",
        &["refute_predicate"],
        <PostgresqlEnum as loco_orm::Model>::COLUMNS
            .iter()
            .find(|c| c.name == "current_mood")
            .unwrap()
            .logical
            != loco_orm::types::LogicalType::Bytes,
    );
}

#[tokio::test]
async fn adapters__postgresql__enum__test_enum_defaults() {
    if rails_skipped() {
        return;
    }
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_enum("mood", ["sad", "ok", "happy"]);
        s.create_table("postgresql_enums", |t| {
            t.id();
            t.enum_native("current_mood", "mood").null();
        });
    })
    .await
    .unwrap();
    m.apply(|s| {
        s.add_column("postgresql_enums", "good_mood", |c| {
            c.enum_native("mood").null().default("happy");
        });
    })
    .await
    .unwrap();
    let cols = m.db().schema().columns("postgresql_enums").await.unwrap();
    let c = cols.iter().find(|c| c.name == "good_mood").unwrap();
    let default = match &c.default {
        Some(DbDefault::Literal(v)) => Some(v.clone()),
        _ => None,
    };
    check("L53", &default);
    // `PostgresqlEnum.new.good_mood`: the default of a record that is not saved.
    let new = PostgresqlGoodEnum::new().new_record(m.db()).await.unwrap();
    check("L54", &key(&new.get(PostgresqlGoodEnum::good_mood)));
}

#[tokio::test]
async fn adapters__postgresql__enum__test_enum_mapping() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    setup(&cx).await;
    raw::execute("INSERT INTO postgresql_enums VALUES (1, 'sad')")
        .run()
        .on(cx.db())
        .await
        .unwrap();
    let first = PostgresqlEnum::query()
        .first()
        .on(cx.db())
        .await
        .unwrap()
        .unwrap();
    check("L62", &key(&first.current_mood));
    first
        .change()
        .set(PostgresqlEnum::current_mood, Some(Mood::Happy))
        .update()
        .on(cx.db())
        .await
        .unwrap();
    let reloaded = PostgresqlEnum::find(Id::new(1)).on(cx.db()).await.unwrap();
    check("L67", &key(&reloaded.current_mood));
}

#[tokio::test]
async fn adapters__postgresql__enum__test_no_oid_warning() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    setup(&cx).await;
    raw::execute("INSERT INTO postgresql_enums VALUES (1, 'sad')")
        .run()
        .on(cx.db())
        .await
        .unwrap();
    // `capture(:stderr) { PostgresqlEnum.first }`: Rails reads the columns and the row. Neither read warns of an unknown type.
    let (first, warned) = captured_warnings(async {
        let columns = cx.db().columns_hash("postgresql_enums").await.unwrap();
        let first = PostgresqlEnum::query().first().on(cx.db()).await.unwrap();
        columns.len() == 2 && first.is_some_and(|row| row.current_mood == Some(Mood::Sad))
    })
    .await;
    check_held(
        "L83",
        &["assert_predicate"],
        first && warned.trim().is_empty(),
    );
}

#[tokio::test]
async fn adapters__postgresql__enum__test_enum_type_cast() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    setup(&cx).await;
    // Assigning `:happy` reads back the label the type stores.
    let draft = PostgresqlEnum::new().set(PostgresqlEnum::current_mood, Some(Mood::Happy));
    let read = draft.attribute(PostgresqlEnum::current_mood);
    check("L90", &read.map(|m| m.as_db().to_owned()));
}

#[tokio::test]
async fn adapters__postgresql__enum__test_assigning_enum_to_nil() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    setup(&cx).await;
    let model = PostgresqlEnum::new().set(PostgresqlEnum::current_mood, None::<Mood>);
    check("L96", &key(&model.attribute(PostgresqlEnum::current_mood)));
    let saved = model.create().on(cx.db()).await;
    check_passes("L97", saved.is_ok());
    let id = saved.unwrap().id;
    let reloaded = PostgresqlEnum::find(id).on(cx.db()).await.unwrap();
    check("L98", &key(&reloaded.current_mood));
}

#[tokio::test]
async fn adapters__postgresql__enum__test_works_with_activerecord_enum() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    setup(&cx).await;
    let model = PostgresqlEnum::new().create().on(cx.db()).await.unwrap();
    model
        .change()
        .set(PostgresqlEnum::current_mood, Some(Mood::Okay))
        .update()
        .on(cx.db())
        .await
        .unwrap();
    let model = PostgresqlEnum::find(model.id).on(cx.db()).await.unwrap();
    check("L198", &key(&model.current_mood));
    model
        .change()
        .set(PostgresqlEnum::current_mood, Some(Mood::Happy))
        .update()
        .on(cx.db())
        .await
        .unwrap();
    let model = PostgresqlEnum::find(model.id).on(cx.db()).await.unwrap();
    check("L204", &matches!(model.current_mood, Some(Mood::Happy)));
}
