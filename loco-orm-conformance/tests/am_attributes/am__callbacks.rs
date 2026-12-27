//! `callbacks_test.rb`: `loco_orm::model_callbacks`.
#![allow(
    clippy::unnecessary_wraps,
    reason = "the callback or column type gives the signature"
)]
use loco_orm::model_callbacks::{Kind, ModelCallbacks, Stop};
use loco_orm_conformance::prelude::*;

/// The state of one `ModelCallbacks.new(options)`.
struct Model {
    callbacks: Vec<Sym>,
    valid: bool,
    before_create_throws: bool,
}

impl Model {
    const fn new() -> Self {
        Self {
            callbacks: Vec::new(),
            valid: true,
            before_create_throws: false,
        }
    }

    fn push(&mut self, name: &'static str) {
        self.callbacks.push(Sym::new(name));
    }

    /// `def create`.
    fn create(&mut self) {
        class()
            .run("create", self, |model| {
                model.push("create");
                Ok(model.valid)
            })
            .unwrap();
    }
}

/// `class ModelCallbacks`. A callback has no value to return: Ruby's `false` is the unit here.
fn class() -> ModelCallbacks<Model> {
    let mut class = ModelCallbacks::new();
    class
        .define("create")
        .define_only("initialize", &[Kind::After])
        .define_only("multiple", &[Kind::Before, Kind::Around])
        .define_only("empty", &[]);
    class
        .before("create", |model: &mut Model| {
            model.push("before_create");
            if model.before_create_throws {
                return Err(Stop::Abort);
            }
            Ok(())
        })
        .unwrap()
        .around("create", |model, rest| {
            model.push("before_around_create");
            rest(model)?;
            model.push("after_around_create");
            Ok(())
        })
        .unwrap()
        .after("create", |model| {
            model.push("after_create");
            Ok(())
        })
        .unwrap()
        .after("create", |model| {
            model.push("final_callback");
            Ok(())
        })
        .unwrap();
    class
}

#[tokio::test]
async fn am__callbacks__test_complete_callback_chain() {
    let _cx = Cx::active_model().await;
    let mut model = Model::new();
    model.create();
    check("L58", &model.callbacks);
}

#[tokio::test]
async fn am__callbacks__test_the_callback_chain_is_not_halted_when_around_or_after_callbacks_return_false(
) {
    let _cx = Cx::active_model().await;
    let mut model = Model::new();
    model.create();
    check("L66", model.callbacks.last().unwrap());
}

#[tokio::test]
async fn am__callbacks__test_the_callback_chain_is_not_halted_when_a_before_callback_returns_false()
{
    // A callback has no value to return but its error, so `before_create_returns: false` is not checked.
    let _cx = Cx::active_model().await;
    let mut model = Model::new();
    model.create();
    check("L72", model.callbacks.last().unwrap());
}

#[tokio::test]
async fn am__callbacks__test_the_callback_chain_is_halted_when_a_callback_throws_abort() {
    let _cx = Cx::active_model().await;
    let mut model = Model::new();
    model.before_create_throws = true;
    model.create();
    check("L78", &model.callbacks);
}

#[tokio::test]
async fn am__callbacks__test_after_callbacks_are_not_executed_if_the_block_returns_false() {
    let _cx = Cx::active_model().await;
    let mut model = Model::new();
    model.valid = false;
    model.create();
    check("L84", &model.callbacks);
}

#[tokio::test]
async fn am__callbacks__test_only_selects_which_types_of_callbacks_should_be_created() {
    let _cx = Cx::active_model().await;
    check("L90", &!class().responds_to("before_initialize"));
    check("L91", &!class().responds_to("around_initialize"));
    check("L92", &class().responds_to("after_initialize"));
}

#[tokio::test]
async fn am__callbacks__test_only_selects_which_types_of_callbacks_should_be_created_from_an_array_list(
) {
    let _cx = Cx::active_model().await;
    check("L96", &class().responds_to("before_multiple"));
    check("L97", &class().responds_to("around_multiple"));
    check("L98", &!class().responds_to("after_multiple"));
}

#[tokio::test]
async fn am__callbacks__test_no_callbacks_should_be_created() {
    let _cx = Cx::active_model().await;
    check("L102", &!class().responds_to("before_empty"));
    check("L103", &!class().responds_to("around_empty"));
    check("L104", &!class().responds_to("after_empty"));
}

type History = Vec<&'static str>;

fn callback1(history: &mut History) -> loco_orm::Result<()> {
    history.push("callback1");
    Ok(())
}

fn callback2(history: &mut History) -> loco_orm::Result<()> {
    history.push("callback2");
    Ok(())
}

/// `class Violin`.
fn violin() -> ModelCallbacks<History> {
    let mut violin = ModelCallbacks::new();
    violin.define("create");
    violin
}

/// `Violin.new.create.history`.
fn create(violin: &ModelCallbacks<History>) -> History {
    let mut history = History::new();
    violin.run("create", &mut history, |_| Ok(true)).unwrap();
    history
}

#[tokio::test]
async fn am__callbacks__test_after_create_callbacks_with_both_callbacks_declared_in_one_line() {
    // `after` takes one callback, so Rails' one line is two calls, as in the test of two lines.
    let _cx = Cx::active_model().await;
    let mut violin1 = violin();
    violin1
        .after("create", callback1)
        .unwrap()
        .after("create", callback2)
        .unwrap();
    check("L140", &create(&violin1));
}

#[tokio::test]
async fn am__callbacks__test_after_create_callbacks_with_both_callbacks_declared_in_different_lines(
) {
    let _cx = Cx::active_model().await;
    let mut violin2 = violin();
    violin2.after("create", callback1).unwrap();
    violin2.after("create", callback2).unwrap();
    check("L144", &create(&violin2));
}
