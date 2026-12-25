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
fn functions_naming(marker: &str) -> usize {
    let program = std::fs::read(std::env::current_exe().unwrap()).unwrap();
    program
        .split(|byte| *byte == 0)
        .filter_map(|name| std::str::from_utf8(name).ok())
        .filter(|name| name.starts_with("_ZN") || name.starts_with("_R"))
        .filter(|name| name.contains(marker))
        .count()
}
