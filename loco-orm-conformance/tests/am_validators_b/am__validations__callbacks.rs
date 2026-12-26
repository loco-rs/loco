//! `validations/callbacks_test.rb`. The history of a dog is kept beside it: a callback is a function of
//! the write, not a method that changes the object.

use std::cell::RefCell;

use loco_orm::error::Op;
use loco_orm_conformance::oracle::Dialect as OracleDialect;
use loco_orm_conformance::prelude::*;

thread_local! {
    static HISTORY: RefCell<Vec<&'static str>> = const { RefCell::new(Vec::new()) };
}

fn log(marker: &'static str) {
    HISTORY.with_borrow_mut(|h| h.push(marker));
}

/// `d.history`, of a new dog each time.
fn history() -> Vec<&'static str> {
    HISTORY.with_borrow_mut(std::mem::take)
}

fn before_marker<M: Model>(_: &mut Draft<'_, M>) -> loco_orm::Result<()> {
    log("before_validation_marker");
    Ok(())
}

fn after_marker<M: Model>(_: &mut Draft<'_, M>) -> loco_orm::Result<()> {
    log("after_validation_marker");
    Ok(())
}

#[model(callbacks)]
struct DogWithMethodCallbacks {
    id: i64,
    name: Option<String>,
}

impl Callbacks for DogWithMethodCallbacks {
    fn callbacks(chain: &mut Chain<Self>) {
        chain
            .before_validation(before_marker)
            .after_validation(after_marker);
    }
}

#[model(callbacks)]
struct DogValidatorsAreProc {
    id: i64,
    name: Option<String>,
}

impl Callbacks for DogValidatorsAreProc {
    fn callbacks(chain: &mut Chain<Self>) {
        chain
            .before_validation(|_| {
                log("before_validation_marker");
                Ok(())
            })
            .after_validation(|_| {
                log("after_validation_marker");
                Ok(())
            });
    }
}

#[model(callbacks)]
struct DogWithTwoValidators {
    id: i64,
    name: Option<String>,
}

impl Callbacks for DogWithTwoValidators {
    fn callbacks(chain: &mut Chain<Self>) {
        chain
            .before_validation(|_| {
                log("before_validation_marker1");
                Ok(())
            })
            .before_validation(|_| {
                log("before_validation_marker2");
                Ok(())
            });
    }
}

/// What a callback returns is not a verdict: only an error stops the write.
#[model(callbacks)]
struct DogBeforeValidatorReturningFalse {
    id: i64,
    name: Option<String>,
}

impl Callbacks for DogBeforeValidatorReturningFalse {
    fn callbacks(chain: &mut Chain<Self>) {
        chain
            .before_validation(|_| {
                let _ = false;
                Ok(())
            })
            .before_validation(|_| {
                log("before_validation_marker2");
                Ok(())
            });
    }
}

#[model(callbacks)]
struct DogBeforeValidatorThrowingAbort {
    id: i64,
    name: Option<String>,
}

impl Callbacks for DogBeforeValidatorThrowingAbort {
    fn callbacks(chain: &mut Chain<Self>) {
        chain
            .before_validation(|_| Err(Error::aborted::<Self>(Op::Create)))
            .before_validation(|_| {
                log("before_validation_marker2");
                Ok(())
            });
    }
}

#[model(callbacks)]
struct DogAfterValidatorReturningFalse {
    id: i64,
    name: Option<String>,
}

impl Callbacks for DogAfterValidatorReturningFalse {
    fn callbacks(chain: &mut Chain<Self>) {
        chain
            .after_validation(|_| {
                let _ = false;
                Ok(())
            })
            .after_validation(|_| {
                log("after_validation_marker");
                Ok(())
            });
    }
}

#[model(callbacks)]
struct DogWithMissingName {
    id: i64,
    #[validate(presence)]
    name: Option<String>,
}

impl Callbacks for DogWithMissingName {
    fn callbacks(chain: &mut Chain<Self>) {
        chain.before_validation(|_| {
            log("before_validation_marker");
            Ok(())
        });
    }
}

#[model(callbacks, contexts = [save])]
struct DogValidatorWithOnCondition {
    id: i64,
    name: Option<String>,
}

impl Callbacks for DogValidatorWithOnCondition {
    fn callbacks(chain: &mut Chain<Self>) {
        chain
            .before_validation_on(Op::Create, before_marker)
            .after_validation_on(Op::Create, after_marker);
    }
}

#[model(callbacks, contexts = [context_a, context_b, save])]
struct DogValidatorWithOnMultipleCondition {
    id: i64,
    name: Option<String>,
}

impl Callbacks for DogValidatorWithOnMultipleCondition {
    fn callbacks(chain: &mut Chain<Self>) {
        chain
            .before_validation_on(DogValidatorWithOnMultipleConditionContext::ContextA, |_| {
                log("before_validation_marker on context_a");
                Ok(())
            })
            .before_validation_on(DogValidatorWithOnMultipleConditionContext::ContextB, |_| {
                log("before_validation_marker on context_b");
                Ok(())
            })
            .before_validation_except_on(
                DogValidatorWithOnMultipleConditionContext::ContextA,
                |_| {
                    log("before_validation_marker except on context_a");
                    Ok(())
                },
            )
            .after_validation_on(DogValidatorWithOnMultipleConditionContext::ContextA, |_| {
                log("after_validation_marker on context_a");
                Ok(())
            })
            .after_validation_on(DogValidatorWithOnMultipleConditionContext::ContextB, |_| {
                log("after_validation_marker on context_b");
                Ok(())
            })
            .after_validation_except_on(
                DogValidatorWithOnMultipleConditionContext::ContextA,
                |_| {
                    log("after_validation_marker except on context_a");
                    Ok(())
                },
            );
    }
}

/// `if: -> { true }` is an `if` in the callback.
#[model(callbacks)]
struct DogValidatorWithIfCondition {
    id: i64,
    name: Option<String>,
}

impl Callbacks for DogValidatorWithIfCondition {
    fn callbacks(chain: &mut Chain<Self>) {
        chain
            .before_validation(|_| {
                if true {
                    log("before_validation_marker1");
                }
                Ok(())
            })
            .before_validation(|_| {
                if false {
                    log("before_validation_marker2");
                }
                Ok(())
            })
            .after_validation(|_| {
                if true {
                    log("after_validation_marker1");
                }
                Ok(())
            })
            .after_validation(|_| {
                if false {
                    log("after_validation_marker2");
                }
                Ok(())
            });
    }
}

#[tokio::test]
async fn am__validations__callbacks__test_if_condition_is_respected_for_before_validation() {
    let _cx = Cx::active_model().await;
    let _ = DogValidatorWithIfCondition::new().validate();
    check("L96", &history());
}

#[tokio::test]
async fn am__validations__callbacks__test_on_condition_is_respected_for_validation_with_matching_context(
) {
    let _cx = Cx::active_model().await;
    let _ = DogValidatorWithOnCondition::new().validate();
    check("L102", &history());
}

#[tokio::test]
async fn am__validations__callbacks__test_on_condition_is_respected_for_validation_without_matching_context(
) {
    let _cx = Cx::active_model().await;
    let _ = DogValidatorWithOnCondition::new()
        .context(DogValidatorWithOnConditionContext::Save)
        .validate();
    check("L108", &history());
}

#[tokio::test]
async fn am__validations__callbacks__test_on_condition_is_respected_for_validation_without_context()
{
    let _cx = Cx::active_model().await;
    // A plain `validate()` of a new record is Active Record's: in the create context.
    if known_gap(OracleDialect::Sqlite, "validate-without-context")
        || known_gap(OracleDialect::Postgres, "validate-without-context")
    {
        return;
    }
    let _ = DogValidatorWithOnCondition::new().validate();
    check("L114", &history());
}

#[tokio::test]
async fn am__validations__callbacks__test_on_multiple_condition_is_respected_for_validation_with_matching_context(
) {
    let _cx = Cx::active_model().await;
    let _ = DogValidatorWithOnMultipleCondition::new()
        .context(DogValidatorWithOnMultipleConditionContext::ContextA)
        .validate();
    check("L120", &history());

    let _ = DogValidatorWithOnMultipleCondition::new()
        .context(DogValidatorWithOnMultipleConditionContext::ContextB)
        .validate();
    check("L124", &history());

    let _ = DogValidatorWithOnMultipleCondition::new()
        .context(DogValidatorWithOnMultipleConditionContext::ContextA)
        .context(DogValidatorWithOnMultipleConditionContext::ContextB)
        .validate();
    check("L133", &history());
}

#[tokio::test]
async fn am__validations__callbacks__test_on_multiple_condition_is_respected_for_validation_without_matching_context(
) {
    let _cx = Cx::active_model().await;
    let _ = DogValidatorWithOnMultipleCondition::new()
        .context(DogValidatorWithOnMultipleConditionContext::Save)
        .validate();
    check("L144", &history());
}

#[tokio::test]
async fn am__validations__callbacks__test_on_multiple_condition_is_respected_for_validation_without_context(
) {
    let _cx = Cx::active_model().await;
    let _ = DogValidatorWithOnMultipleCondition::new().validate();
    check("L150", &history());
}

#[tokio::test]
async fn am__validations__callbacks__test_before_validation_and_after_validation_callbacks_should_be_called(
) {
    let _cx = Cx::active_model().await;
    let _ = DogWithMethodCallbacks::new().validate();
    check("L156", &history());
}

#[tokio::test]
async fn am__validations__callbacks__test_before_validation_and_after_validation_callbacks_should_be_called_with_proc(
) {
    let _cx = Cx::active_model().await;
    let _ = DogValidatorsAreProc::new().validate();
    check("L162", &history());
}

#[tokio::test]
async fn am__validations__callbacks__test_before_validation_and_after_validation_callbacks_should_be_called_in_declared_order(
) {
    let _cx = Cx::active_model().await;
    let _ = DogWithTwoValidators::new().validate();
    check("L168", &history());
}

#[tokio::test]
async fn am__validations__callbacks__test_further_callbacks_should_not_be_called_if_before_validation_throws_abort(
) {
    let _cx = Cx::active_model().await;
    let output = DogBeforeValidatorThrowingAbort::new().validate();
    check_errors("L174", &output);
    check("L174", &history());
    check("L175", &output.is_ok());
}

#[tokio::test]
async fn am__validations__callbacks__test_further_callbacks_should_be_called_if_before_validation_returns_false(
) {
    let _cx = Cx::active_model().await;
    let output = DogBeforeValidatorReturningFalse::new().validate();
    check("L181", &history());
    check("L182", &output.is_ok());
}

#[tokio::test]
async fn am__validations__callbacks__test_further_callbacks_should_be_called_if_after_validation_returns_false(
) {
    let _cx = Cx::active_model().await;
    let _ = DogAfterValidatorReturningFalse::new().validate();
    check("L188", &history());
}

#[tokio::test]
async fn am__validations__callbacks__test_validation_test_should_be_done() {
    let _cx = Cx::active_model().await;
    let output = DogWithMissingName::new().validate();
    check_errors("L194", &output);
    check("L194", &history());
    check("L195", &output.is_ok());
}
