//! Names that need quotes: PostgreSQL types that are keywords, have capitals or spaces, and
//! any name with a double quote in it.

#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    non_upper_case_globals
)]

use std::ops::Bound;

use super::common;

use common::F;
use loco_orm::migrate::prelude::*;
use loco_orm::migrate::{ColType, DumpOptions, Migrator};
use loco_orm::pg::{
    composite_text, Composite, CompositeType, CustomRange, CustomRangeType, PgRange,
};
use loco_orm::prelude::*;

use loco_orm::{raw, Reflect};

macro_rules! composites {
    ($($ty:ident = $name:literal),+ $(,)?) => {$(
        pub struct $ty;
        impl CompositeType for $ty {
            const NAME: &'static str = $name;
            type Value = String;
            fn dump(v: &String) -> String {
                composite_text(&[Some(v.clone())])
            }
            fn load(fields: &[Option<String>]) -> Result<String, String> {
                fields[0].clone().ok_or_else(|| "null".to_owned())
            }
        }
    )+};
}
composites!(
    Order = "order",
    MyType = "MyType",
    Spaced = "my type",
    Quote = "we\"ird"
);

pub struct Select;
impl CustomRangeType for Select {
    const NAME: &'static str = "Select";
    const MULTI_NAME: &'static str = "Select_multirange";
    type Subtype = f64;
}

#[db_enum(native = "Table")]
pub enum Mood {
    Sad,
    Glad,
}

#[model(table_name = "typed")]
pub struct Typed {
    pub id: Id<Typed>,
    pub a: Composite<Order>,
    pub b: Composite<MyType>,
    pub c: Composite<Spaced>,
    pub d: Composite<Quote>,
    pub e: PgRange<CustomRange<Select>>,
    pub f: Mood,
    pub g: i32,
}

fn typed() -> Migrations {
    Migrations::new().add(
        1,
        "typed",
        F(|s| {
            for name in ["order", "MyType", "my type", "we\"ird"] {
                s.create_type(name, [("text", ColType::Text)]);
            }
            s.create_range_type("Select", ColType::Double, None, None);
            s.create_enum("Table", ["sad", "glad"]);
            s.create_domain("user", ColType::Integer);
            s.create_table("typed", |t| {
                t.id();
                t.composite("a", "order");
                t.composite("b", "MyType");
                t.composite("c", "my type");
                t.composite("d", "we\"ird");
                t.composite("e", "Select");
                t.enum_native("f", "Table");
                t.composite("g", "user");
            });
        }),
    )
}

#[tokio::test]
async fn types_whose_names_need_quotes_work_in_migrations_and_models() {
    let Some(db) = common::pg("quoted_types").await else {
        return;
    };
    let migrator = Migrator::new(&db, typed());
    migrator.up().await.unwrap();
    let row = Typed::create(NewTyped {
        a: Composite("one".into()),
        b: Composite("two".into()),
        c: Composite("three".into()),
        d: Composite("four".into()),
        e: PgRange::new(
            Bound::Included(CustomRange(1.0)),
            Bound::Excluded(CustomRange(2.0)),
        ),
        f: Mood::Glad,
        g: 7,
    })
    .on(&db)
    .await
    .unwrap();
    let found = Typed::filter(
        Typed::a.eq(row.a.clone())
            & Typed::b.eq(row.b.clone())
            & Typed::c.eq(row.c.clone())
            & Typed::d.eq(row.d.clone())
            & Typed::e.eq(row.e.clone())
            & Typed::f.in_list([Mood::Glad])
            & Typed::g.eq(7),
    )
    .first()
    .on(&db)
    .await
    .unwrap()
    .unwrap();
    assert_eq!(found.id, row.id);
    assert_eq!(found.b.0, "two");

    // The dump of these columns is the same migration.
    let text = db
        .dump_schema(&DumpOptions::default())
        .await
        .unwrap()
        .render();
    assert!(text.contains("typed"), "{text}");
    migrator.down(1).await.unwrap();
}

#[tokio::test]
async fn a_type_name_cannot_add_sql() {
    let Some(db) = common::pg("quoted_type_sql").await else {
        return;
    };
    let migrations = Migrations::new().add(
        1,
        "injected",
        F(|s| {
            s.create_table("t", |t| {
                t.id();
                t.composite("x", "text, injected integer");
            });
        }),
    );
    let err = Migrator::new(&db, migrations).up().await.unwrap_err();
    assert!(
        err.to_string()
            .contains(r#"type "text, injected integer" does not exist"#),
        "{err}"
    );
}

#[model(table_name = "par\"ents")]
pub struct Parent {
    pub id: Id<Parent>,
    #[column(name = "na\"me")]
    pub name: String,
}

#[tokio::test]
async fn a_double_quote_in_a_name_is_allowed_in_migrations_as_in_models() {
    for db in common::dbs("quoted_names").await {
        let migrations = Migrations::new()
            .add(
                1,
                "tables",
                F(|s| {
                    s.create_table("par\"ents", |t| {
                        t.id();
                        t.string("na\"me").default("x");
                        t.index("na\"me").name("by_na\"me");
                        t.integer("old").default(0);
                    });
                    s.create_table("chi\"ldren", |t| {
                        t.id();
                        t.references("par\"ent_id", "par\"ents")
                            .foreign_key(true)
                            .name("to_\"parent");
                    });
                }),
            )
            .add(
                2,
                "changes",
                F(|s| {
                    s.rename_column("par\"ents", "old", "o\"ld");
                    s.add_check_constraint("par\"ents", "long\"er", "length(\"na\"\"me\") > 0");
                    s.remove_column_with("par\"ents", "o\"ld", |t| {
                        t.integer().default(0);
                    });
                }),
            );
        let migrator = Migrator::new(&db, migrations);
        migrator.up().await.unwrap();
        let row = Parent::create(NewParent { name: "a".into() })
            .on(&db)
            .await
            .unwrap();
        raw::execute(&format!(
            "INSERT INTO \"chi\"\"ldren\" (\"par\"\"ent_id\") VALUES ({})",
            row.id.into_inner()
        ))
        .run()
        .on(&db)
        .await
        .unwrap();
        let keys = db.schema().foreign_keys("chi\"ldren").await.unwrap();
        assert_eq!(keys[0].name.as_deref(), Some("to_\"parent"));
        assert_eq!(keys[0].to_table, "par\"ents");
        migrator.down(1).await.unwrap();
        assert_eq!(
            Parent::filter(Parent::name.eq("a"))
                .count()
                .on(&db)
                .await
                .unwrap(),
            1
        );
        migrator.up().await.unwrap();
        migrator.down(2).await.unwrap();
    }
}
