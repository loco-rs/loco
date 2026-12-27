//! `validations/conditional_validation_test.rb`: `validates_length_of :title, maximum: 5, too_long: "hoo %{count}"`
//! under conditions.

use loco_orm_conformance::prelude::*;

use crate::am__validations__inclusion_validation::{invalid, valid};

/// `Topic#condition_is_true`.
fn condition_is_true<M: Model>(_topic: &Draft<'_, M>) -> bool {
    true
}

/// `Topic#condition_is_false`.
fn condition_is_false<M: Model>(_topic: &Draft<'_, M>) -> bool {
    false
}

/// `if: :condition_is_true`.
#[model(primary_key = none)]
struct TopicIfTrue {
    #[validate(length(maximum = 5, message = "hoo %{count}"), when = condition_is_true)]
    title: Option<String>,
    content: Option<String>,
}

#[tokio::test]
async fn am__validations__conditional_validation__test_if_validation_using_method_true() {
    let _cx = Cx::active_model().await;
    let t = TopicIfTrue::new()
        .set(TopicIfTrue::title, "uhohuhoh")
        .set(TopicIfTrue::content, "whatever")
        .validate();
    invalid("L16", &t);
    let errors = t.unwrap_err();
    check("L17", &!errors.on(TopicIfTrue::title).is_empty());
    check("L18", &errors.on(TopicIfTrue::title).to_vec());
}

/// `if: [:condition_is_true, :condition_is_true]`.
#[model(primary_key = none)]
struct TopicIfArrayOfTrue {
    #[validate(length(maximum = 5, message = "hoo %{count}"), when = [condition_is_true, condition_is_true])]
    title: Option<String>,
    content: Option<String>,
}

#[tokio::test]
async fn am__validations__conditional_validation__test_if_validation_using_array_of_true_methods() {
    let _cx = Cx::active_model().await;
    let t = TopicIfArrayOfTrue::new()
        .set(TopicIfArrayOfTrue::title, "uhohuhoh")
        .set(TopicIfArrayOfTrue::content, "whatever")
        .validate();
    invalid("L24", &t);
    let errors = t.unwrap_err();
    check("L25", &!errors.on(TopicIfArrayOfTrue::title).is_empty());
    check("L26", &errors.on(TopicIfArrayOfTrue::title).to_vec());
}

/// `unless: [:condition_is_false, :condition_is_false]`.
#[model(primary_key = none)]
struct TopicUnlessArrayOfFalse {
    #[validate(length(maximum = 5, message = "hoo %{count}"), unless = [condition_is_false, condition_is_false])]
    title: Option<String>,
    content: Option<String>,
}

#[tokio::test]
async fn am__validations__conditional_validation__test_unless_validation_using_array_of_false_methods(
) {
    let _cx = Cx::active_model().await;
    let t = TopicUnlessArrayOfFalse::new()
        .set(TopicUnlessArrayOfFalse::title, "uhohuhoh")
        .set(TopicUnlessArrayOfFalse::content, "whatever")
        .validate();
    invalid("L32", &t);
    let errors = t.unwrap_err();
    check(
        "L33",
        &!errors.on(TopicUnlessArrayOfFalse::title).is_empty(),
    );
    check("L34", &errors.on(TopicUnlessArrayOfFalse::title).to_vec());
}

/// `unless: :condition_is_true`.
#[model(primary_key = none)]
struct TopicUnlessTrue {
    #[validate(length(maximum = 5, message = "hoo %{count}"), unless = condition_is_true)]
    title: Option<String>,
    content: Option<String>,
}

#[tokio::test]
async fn am__validations__conditional_validation__test_unless_validation_using_method_true() {
    let _cx = Cx::active_model().await;
    let t = TopicUnlessTrue::new()
        .set(TopicUnlessTrue::title, "uhohuhoh")
        .set(TopicUnlessTrue::content, "whatever")
        .validate();
    valid("L41", &t);
    check(
        "L42",
        &t.err()
            .unwrap_or_default()
            .on(TopicUnlessTrue::title)
            .to_vec(),
    );
}

/// `if: [:condition_is_true, :condition_is_false]`.
#[model(primary_key = none)]
struct TopicIfArrayOfTrueAndFalse {
    #[validate(length(maximum = 5, message = "hoo %{count}"), when = [condition_is_true, condition_is_false])]
    title: Option<String>,
    content: Option<String>,
}

#[tokio::test]
async fn am__validations__conditional_validation__test_if_validation_using_array_of_true_and_false_methods(
) {
    let _cx = Cx::active_model().await;
    let t = TopicIfArrayOfTrueAndFalse::new()
        .set(TopicIfArrayOfTrueAndFalse::title, "uhohuhoh")
        .set(TopicIfArrayOfTrueAndFalse::content, "whatever")
        .validate();
    valid("L48", &t);
    check(
        "L49",
        &t.err()
            .unwrap_or_default()
            .on(TopicIfArrayOfTrueAndFalse::title)
            .to_vec(),
    );
}

/// `unless: [:condition_is_true, :condition_is_false]`.
#[model(primary_key = none)]
struct TopicUnlessArrayOfTrueAndFalse {
    #[validate(length(maximum = 5, message = "hoo %{count}"), unless = [condition_is_true, condition_is_false])]
    title: Option<String>,
    content: Option<String>,
}

#[tokio::test]
async fn am__validations__conditional_validation__test_unless_validation_using_array_of_true_and_false_methods(
) {
    let _cx = Cx::active_model().await;
    let t = TopicUnlessArrayOfTrueAndFalse::new()
        .set(TopicUnlessArrayOfTrueAndFalse::title, "uhohuhoh")
        .set(TopicUnlessArrayOfTrueAndFalse::content, "whatever")
        .validate();
    valid("L55", &t);
    check(
        "L56",
        &t.err()
            .unwrap_or_default()
            .on(TopicUnlessArrayOfTrueAndFalse::title)
            .to_vec(),
    );
}

/// `if: :condition_is_false`.
#[model(primary_key = none)]
struct TopicIfFalse {
    #[validate(length(maximum = 5, message = "hoo %{count}"), when = condition_is_false)]
    title: Option<String>,
    content: Option<String>,
}

#[tokio::test]
async fn am__validations__conditional_validation__test_if_validation_using_method_false() {
    let _cx = Cx::active_model().await;
    let t = TopicIfFalse::new()
        .set(TopicIfFalse::title, "uhohuhoh")
        .set(TopicIfFalse::content, "whatever")
        .validate();
    valid("L63", &t);
    check(
        "L64",
        &t.err().unwrap_or_default().on(TopicIfFalse::title).to_vec(),
    );
}

/// `unless: :condition_is_false`.
#[model(primary_key = none)]
struct TopicUnlessFalse {
    #[validate(length(maximum = 5, message = "hoo %{count}"), unless = condition_is_false)]
    title: Option<String>,
    content: Option<String>,
}

#[tokio::test]
async fn am__validations__conditional_validation__test_unless_validation_using_method_false() {
    let _cx = Cx::active_model().await;
    let t = TopicUnlessFalse::new()
        .set(TopicUnlessFalse::title, "uhohuhoh")
        .set(TopicUnlessFalse::content, "whatever")
        .validate();
    invalid("L71", &t);
    let errors = t.unwrap_err();
    check("L72", &!errors.on(TopicUnlessFalse::title).is_empty());
    check("L73", &errors.on(TopicUnlessFalse::title).to_vec());
}

/// `if: Proc.new { |r| r.content.size > 4 }`.
#[model(primary_key = none)]
struct TopicIfBlockTrue {
    #[validate(length(maximum = 5, message = "hoo %{count}"), when = |topic| topic.get(TopicIfBlockTrue::content).is_some_and(|content| content.len() > 4))]
    title: Option<String>,
    content: Option<String>,
}

#[tokio::test]
async fn am__validations__conditional_validation__test_if_validation_using_block_true() {
    let _cx = Cx::active_model().await;
    let t = TopicIfBlockTrue::new()
        .set(TopicIfBlockTrue::title, "uhohuhoh")
        .set(TopicIfBlockTrue::content, "whatever")
        .validate();
    invalid("L81", &t);
    let errors = t.unwrap_err();
    check("L82", &!errors.on(TopicIfBlockTrue::title).is_empty());
    check("L83", &errors.on(TopicIfBlockTrue::title).to_vec());
}

/// `unless: Proc.new { |r| r.content.size > 4 }`.
#[model(primary_key = none)]
struct TopicUnlessBlockTrue {
    #[validate(length(maximum = 5, message = "hoo %{count}"), unless = |topic| topic.get(TopicUnlessBlockTrue::content).is_some_and(|content| content.len() > 4))]
    title: Option<String>,
    content: Option<String>,
}

#[tokio::test]
async fn am__validations__conditional_validation__test_unless_validation_using_block_true() {
    let _cx = Cx::active_model().await;
    let t = TopicUnlessBlockTrue::new()
        .set(TopicUnlessBlockTrue::title, "uhohuhoh")
        .set(TopicUnlessBlockTrue::content, "whatever")
        .validate();
    valid("L91", &t);
    check(
        "L92",
        &t.err()
            .unwrap_or_default()
            .on(TopicUnlessBlockTrue::title)
            .to_vec(),
    );
}

/// `if: Proc.new { |r| r.title != "uhohuhoh" }`.
#[model(primary_key = none)]
struct TopicIfBlockFalse {
    #[validate(length(maximum = 5, message = "hoo %{count}"), when = |topic| topic.get(TopicIfBlockFalse::title).as_deref() != Some("uhohuhoh"))]
    title: Option<String>,
    content: Option<String>,
}

#[tokio::test]
async fn am__validations__conditional_validation__test_if_validation_using_block_false() {
    let _cx = Cx::active_model().await;
    let t = TopicIfBlockFalse::new()
        .set(TopicIfBlockFalse::title, "uhohuhoh")
        .set(TopicIfBlockFalse::content, "whatever")
        .validate();
    valid("L100", &t);
    check(
        "L101",
        &t.err()
            .unwrap_or_default()
            .on(TopicIfBlockFalse::title)
            .to_vec(),
    );
}

/// `unless: Proc.new { |r| r.title != "uhohuhoh" }`.
#[model(primary_key = none)]
struct TopicUnlessBlockFalse {
    #[validate(length(maximum = 5, message = "hoo %{count}"), unless = |topic| topic.get(TopicUnlessBlockFalse::title).as_deref() != Some("uhohuhoh"))]
    title: Option<String>,
    content: Option<String>,
}

#[tokio::test]
async fn am__validations__conditional_validation__test_unless_validation_using_block_false() {
    let _cx = Cx::active_model().await;
    let t = TopicUnlessBlockFalse::new()
        .set(TopicUnlessBlockFalse::title, "uhohuhoh")
        .set(TopicUnlessBlockFalse::content, "whatever")
        .validate();
    invalid("L109", &t);
    let errors = t.unwrap_err();
    check("L110", &!errors.on(TopicUnlessBlockFalse::title).is_empty());
    check("L111", &errors.on(TopicUnlessBlockFalse::title).to_vec());
}

/// `if: :condition_is_true, unless: :condition_is_true`.
#[model(primary_key = none)]
struct TopicIfTrueAndUnlessTrue {
    #[validate(length(maximum = 5, message = "hoo %{count}"), when = condition_is_true, unless = condition_is_true)]
    title: Option<String>,
    content: Option<String>,
}

#[tokio::test]
async fn am__validations__conditional_validation__test_validation_using_combining_if_true_and_unless_true_conditions(
) {
    let _cx = Cx::active_model().await;
    let t = TopicIfTrueAndUnlessTrue::new()
        .set(TopicIfTrueAndUnlessTrue::title, "uhohuhoh")
        .set(TopicIfTrueAndUnlessTrue::content, "whatever")
        .validate();
    valid("L117", &t);
    check(
        "L118",
        &t.err()
            .unwrap_or_default()
            .on(TopicIfTrueAndUnlessTrue::title)
            .to_vec(),
    );
}

/// `if: :condition_is_true, unless: :condition_is_false`.
#[model(primary_key = none)]
struct TopicIfTrueAndUnlessFalse {
    #[validate(length(maximum = 5, message = "hoo %{count}"), when = condition_is_true, unless = condition_is_false)]
    title: Option<String>,
    content: Option<String>,
}

#[tokio::test]
async fn am__validations__conditional_validation__test_validation_using_combining_if_true_and_unless_false_conditions(
) {
    let _cx = Cx::active_model().await;
    let t = TopicIfTrueAndUnlessFalse::new()
        .set(TopicIfTrueAndUnlessFalse::title, "uhohuhoh")
        .set(TopicIfTrueAndUnlessFalse::content, "whatever")
        .validate();
    invalid("L124", &t);
    let errors = t.unwrap_err();
    check(
        "L125",
        &!errors.on(TopicIfTrueAndUnlessFalse::title).is_empty(),
    );
    check(
        "L126",
        &errors.on(TopicIfTrueAndUnlessFalse::title).to_vec(),
    );
}
