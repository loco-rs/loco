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

    let (bare, checked) = (
        functions_naming("Barerecord"),
        functions_naming("Checkedrecord"),
    );
    // A model without callbacks is written by code this crate compiles once.
    assert!(
        bare <= 230,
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
