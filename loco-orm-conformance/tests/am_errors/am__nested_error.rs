//! `activemodel/test/cases/nested_error_test.rb`: 4 manifest rows.
//!
//! A nested error is the inner error filed in another record's set: `errors.push(inner)`, with `on`/`of_kind`
//! for another attribute or type. It holds no record (`error.base`, L15 and L27).

use crate::support::options;
use loco_orm::error::{ErrorKind, ValidationError, ValidationErrors};
use loco_orm::Build;
use loco_orm_conformance::oracle::{unchecked, Dialect as OracleDialect};
use loco_orm_conformance::prelude::*;

#[model(primary_key = none)]
struct Topic {
    title: Option<String>,
    author_name: Option<String>,
}

#[model(primary_key = none)]
struct Reply {
    parent: Option<String>,
    author_name: Option<String>,
}

/// `ActiveModel::Error.new(topic, :title, :not_enough, ..)`.
fn inner() -> ValidationError {
    ValidationError::new(Topic::title, ErrorKind::Named("not_enough"))
}

/// `message: Proc.new { |model, options| "not good enough for #{model.author_name}" }`. An error holds no
/// record, so the caller hands the message over with the topic's text in it.
fn not_good_enough(model: &Build<Topic>) -> String {
    let author = model.attribute(Topic::author_name).unwrap();
    format!("not good enough for {author}")
}

/// `Reply.new(author_name: "Mark")`, whose errors take the topic's in.
fn on_a_reply(inner: ValidationError) -> ValidationError {
    let reply = Reply::new().set(Reply::author_name, "Mark");
    let mut errors = reply.validate().err().unwrap_or_default();
    errors.push(inner);
    errors.first().unwrap()
}

/// The error as the reply's errors hold it.
fn nested(inner: ValidationError) -> ValidationError {
    let mut reply = ValidationErrors::new();
    reply.push(inner);
    reply.first().unwrap()
}

#[tokio::test]
async fn am__nested_error__test_initialize() {
    let _cx = Cx::active_model().await;
    if known_gap(OracleDialect::current(), "error-holds-no-record") {
        return;
    }
    let error = nested(inner().with_option("count", 2));
    unchecked("L15", &["assert_equal"], "an error holds no record");
    check("L16", &Sym::new(error.attribute()));
    check("L17", &Sym::new(error.kind().code()));
    check("L18", &options(error.options(), &[]));
}

#[tokio::test]
async fn am__nested_error__test_initialize_with_overriding_attribute_and_type() {
    let _cx = Cx::active_model().await;
    if known_gap(OracleDialect::current(), "error-holds-no-record") {
        return;
    }
    let inner = inner().with_option("count", 2);
    let error = nested(
        inner
            .clone()
            .on(Reply::parent)
            .of_kind(ErrorKind::Named("foo")),
    );
    unchecked("L27", &["assert_equal"], "an error holds no record");
    check("L28", &Sym::new(error.attribute()));
    check("L29", &Sym::new(error.kind().code()));
    check("L30", &options(error.options(), &[]));
}

#[tokio::test]
async fn am__nested_error__test_message() {
    let _cx = Cx::active_model().await;
    let topic = Topic::new().set(Topic::author_name, "Bruce");
    let error = on_a_reply(inner().with_message(not_good_enough(&topic)));
    check("L41", &error.message());
}

#[tokio::test]
async fn am__nested_error__test_full_message() {
    let _cx = Cx::active_model().await;
    let topic = Topic::new().set(Topic::author_name, "Bruce");
    let error = on_a_reply(inner().with_message(not_good_enough(&topic)));
    check("L52", &error.full_message());
}
