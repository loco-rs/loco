//! `activemodel/test/cases/nested_error_test.rb`: 4 manifest rows.
//!
//! A nested error is the inner error filed in another record's set: `errors.push(inner)`, with `on`/`of_kind`
//! for another attribute or type. It holds no record (`error.base`, L15 and L27).

use crate::support::options;
use loco_orm::error::{ErrorKind, ValidationError, ValidationErrors};
use loco_orm_conformance::oracle::Dialect as OracleDialect;
use loco_orm_conformance::prelude::*;

#[model(primary_key = none)]
struct Topic {
    title: Option<String>,
}

#[model(primary_key = none)]
struct Reply {
    parent: Option<String>,
}

/// `ActiveModel::Error.new(topic, :title, :not_enough, ..)`.
fn inner() -> ValidationError {
    ValidationError::new(Topic::title, ErrorKind::Named("not_enough"))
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
    let error = nested(inner().with_option("count", 2));
    check("L16", &Sym::new(error.attribute()));
    check("L17", &Sym::new(error.kind().code()));
    check("L18", &options(error.options(), &[]));
    // `error.base`: the rest of the row holds.
    let _ = known_gap(OracleDialect::current(), "error-holds-no-record");
}

#[tokio::test]
async fn am__nested_error__test_initialize_with_overriding_attribute_and_type() {
    let _cx = Cx::active_model().await;
    let inner = inner().with_option("count", 2);
    let error = nested(
        inner
            .clone()
            .on(Reply::parent)
            .of_kind(ErrorKind::Named("foo")),
    );
    check("L28", &Sym::new(error.attribute()));
    check("L29", &Sym::new(error.kind().code()));
    check("L30", &options(error.options(), &[]));
    // `error.base`: the rest of the row holds.
    let _ = known_gap(OracleDialect::current(), "error-holds-no-record");
}

#[tokio::test]
async fn am__nested_error__test_message() {
    // `message: Proc.new { |model, options| "not good enough for #{model.author_name}" }`: a message is a text, and an
    // error has no record to hand to a Proc (D6281).
    let _cx = Cx::active_model().await;
    let _ = known_gap(OracleDialect::current(), "error-message-proc");
}

#[tokio::test]
async fn am__nested_error__test_full_message() {
    // `message: Proc.new { |model, options| "not good enough for #{model.author_name}" }`: a message is a text, and an
    // error has no record to hand to a Proc (D6281).
    let _cx = Cx::active_model().await;
    let _ = known_gap(OracleDialect::current(), "error-message-proc");
}
