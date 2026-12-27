//! What a model of an application compiles when its whole write path is used.
#![cfg(all(feature = "console", feature = "sqlite"))]

use loco_orm::console::ConsoleRegister;
use loco_orm::prelude::*;

#[model]
pub struct Barerecord {
    pub id: i64,
    pub title: String,
    pub body: Option<String>,
    pub views: i64,
}

#[model]
pub struct Checkedrecord {
    pub id: i64,
    #[validate(presence, length(minimum = 2))]
    pub title: String,
    #[validate(length(maximum = 80))]
    pub body: Option<String>,
    #[validate(presence)]
    pub author: String,
    #[validate(presence)]
    pub editor: String,
    #[validate(length(maximum = 80))]
    pub summary: Option<String>,
    pub views: i64,
}

#[model]
#[has_many(leafrecords: Leafrecord)]
#[has_one(oldest_twig: Leafrecord)]
pub struct Trunkrecord {
    pub id: i64,
    pub title: String,
}

#[model]
#[belongs_to(trunkrecord: Trunkrecord)]
pub struct Leafrecord {
    pub id: i64,
    pub trunkrecord_id: i64,
    pub title: String,
}

/// A relation compiles its links, its key and its read: what describes it is data.
#[test]
fn a_relation_compiles_few_functions() {
    let mut engine = loco_orm::console::rhai::Engine::new();
    Trunkrecord::register(&mut engine);
    Leafrecord::register(&mut engine);
    assert_eq!(Trunkrecord::relation_infos().len(), 2);
    assert_eq!(Leafrecord::relation_infos().len(), 1);
    let functions = functions_naming("oldest_twig");
    assert!(functions <= 6, "{functions} functions for one relation");
}

/// The compiler compiles a function again when a struct its type arguments name has other fields:
/// the values rhai holds name the model by a type that has none.
#[test]
fn the_values_of_a_script_do_not_name_the_fields_of_a_model() {
    use loco_orm::console::model::{ConsoleQuery, ConsoleRecord};
    for name in [
        std::any::type_name::<ConsoleRecord<Barerecord>>(),
        std::any::type_name::<ConsoleQuery<Barerecord>>(),
    ] {
        assert!(!name.contains("::Barerecord"), "{name}");
    }
}

/// The model's rules are one function: a rule names its column and shares the code that reads it.
#[test]
fn rules_add_few_functions_to_a_model() {
    let mut engine = loco_orm::console::rhai::Engine::new();
    Barerecord::register(&mut engine);
    Checkedrecord::register(&mut engine);
    let bare = Barerecord::new().set(Barerecord::title, "t");
    assert!(bare.validate().is_ok());
    let checked = Checkedrecord::new().set(Checkedrecord::title, "t");
    assert!(checked.validate().is_err());

    // The values a script holds name the model by its tag, not by the model.
    let shims = functions_naming("__BarerecordTag");
    assert!(shims <= 90, "{shims} functions for the values of a script");
    let (bare, checked) = (
        functions_naming("Barerecord") - shims,
        functions_naming("Checkedrecord") - functions_naming("__CheckedrecordTag"),
    );
    // A model without callbacks is written by code this crate compiles once, and what only passes
    // the model on is part of its caller.
    assert!(
        bare <= 100,
        "{bare} functions for a model without callbacks"
    );
    assert!(
        checked <= bare + 12,
        "{bare} functions, {checked} with rules"
    );
}

/// A model whose writes take every step, written from more than one module.
mod stepped {
    use super::*;

    #[model(callbacks)]
    #[has_many(stepkids: Stepkid, dependent = delete)]
    pub struct Steppedrecord {
        pub id: i64,
        #[validate(uniqueness)]
        pub title: String,
        pub password_digest: Option<String>,
    }

    impl Callbacks for Steppedrecord {}

    #[model]
    #[belongs_to(steppedrecord: Steppedrecord)]
    pub struct Stepkid {
        pub id: i64,
        pub steppedrecord_id: i64,
    }
}

macro_rules! writers {
    ($($module:ident),*) => {$(
        mod $module {
            use super::stepped::Steppedrecord;
            use super::*;

            pub async fn write() -> loco_orm::Result<()> {
                let new = Steppedrecord::new().set(Steppedrecord::title, stringify!($module));
                let row = new.create().await?;
                let row = row.change().set(Steppedrecord::title, "u").update().await?;
                row.destroy().await
            }
        }
    )*};
}
writers!(first_writer, second_writer, third_writer);

/// The steps of a write are named by a table: each is compiled in the model's unit, once, however
/// many modules write the model.
#[test]
fn the_steps_of_a_write_are_compiled_once() {
    let writers: [std::pin::Pin<Box<dyn Future<Output = loco_orm::Result<()>>>>; 3] = [
        Box::pin(first_writer::write()),
        Box::pin(second_writer::write()),
        Box::pin(third_writer::write()),
    ];
    let _ = std::hint::black_box(writers);
    let mut steps: Vec<_> = symbols_naming("Steppedrecord")
        .into_iter()
        .filter(|name| name.contains("Steps") || name.contains("5write5steps"))
        .collect();
    assert!(steps.iter().any(|name| name.contains("drafted")));
    assert!(steps.iter().any(|name| name.contains("dependents")));
    steps.sort();
    let all = steps.len();
    steps.dedup();
    assert_eq!(all, steps.len(), "a step is compiled more than once");
}

#[model]
pub struct Plainwritten {
    pub id: i64,
    pub title: String,
}

#[model(callbacks)]
pub struct Hookwritten {
    pub id: i64,
    pub title: String,
}

impl Callbacks for Hookwritten {}

macro_rules! written {
    ($model:ident) => {
        async {
            let row = $model::new().set($model::title, "t").create().await?;
            let row = row.change().set($model::title, "u").update().await?;
            row.destroy().await
        }
    };
}

/// The chain of callbacks and the order it runs in are compiled in the ORM: a model that turns
/// callbacks on compiles the calls of its own hooks and little else.
#[test]
fn callbacks_add_few_functions_to_a_model() {
    let writes: [Listing; 2] = [
        Box::pin(written!(Plainwritten)),
        Box::pin(written!(Hookwritten)),
    ];
    let _ = std::hint::black_box(writes);
    let (plain, hooked) = (
        functions_naming("Plainwritten"),
        functions_naming("Hookwritten"),
    );
    assert!(plain > 0);
    assert!(
        hooked <= plain + 60,
        "{plain} functions, {hooked} with callbacks"
    );
}

#[model]
pub struct Listedrecord {
    pub id: i64,
    pub title: String,
}

type Listing = std::pin::Pin<Box<dyn Future<Output = loco_orm::Result<()>>>>;

fn lists() -> Listing {
    Box::pin(async {
        Listedrecord::all().await?;
        Listedrecord::filter(Listedrecord::title.eq("t"))
            .paginate(1, 10)
            .await?;
        Ok(())
    })
}

/// A query that loads no relation compiles nothing of what loads one.
#[test]
fn a_query_without_loads_does_not_compile_the_joined_read() {
    std::hint::black_box(lists as fn() -> Listing);
    let listing = symbols_naming("Listedrecord");
    assert!(listing.iter().any(|name| name.contains("paginate")));
    let joined: Vec<_> = listing
        .iter()
        .filter(|name| {
            ["all_joined", "group_parents", "load_together", "load_rows"]
                .iter()
                .any(|part| name.contains(part))
        })
        .collect();
    assert!(joined.is_empty(), "{joined:#?}");
    assert!(
        listing.len() <= 230,
        "{} functions for a list",
        listing.len()
    );
}

fn functions_naming(marker: &str) -> usize {
    symbols_naming(marker).len()
}

fn symbols_naming(marker: &str) -> Vec<String> {
    let program = std::fs::read(std::env::current_exe().unwrap()).unwrap();
    program
        .split(|byte| *byte == 0)
        .filter_map(|name| std::str::from_utf8(name).ok())
        .filter(|name| name.starts_with("_ZN") || name.starts_with("_R"))
        .filter(|name| name.contains(marker))
        .map(str::to_owned)
        .collect()
}
