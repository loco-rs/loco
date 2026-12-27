//! `ModelCallbacks`: callbacks around a step of a plain type (Rails `ActiveModel::Callbacks`).
#![allow(
    clippy::unnecessary_wraps,
    reason = "the callback or column type gives the signature"
)]

use loco_orm::model_callbacks::{Kind, ModelCallbacks, Stop};
use loco_orm::Error;

type Log = Vec<&'static str>;

fn callbacks() -> ModelCallbacks<Log> {
    let mut callbacks = ModelCallbacks::new();
    callbacks.define("create");
    callbacks
}

fn step(log: &mut Log) -> loco_orm::Result<bool> {
    log.push("create");
    Ok(true)
}

#[test]
fn callbacks_nest_in_the_order_they_were_registered() {
    let mut c = callbacks();
    c.after("create", |log| {
        log.push("after 1");
        Ok(())
    })
    .unwrap();
    c.before("create", |log| {
        log.push("before 1");
        Ok(())
    })
    .unwrap();
    c.around("create", |log, rest| {
        log.push("in");
        rest(log)?;
        log.push("out");
        Ok(())
    })
    .unwrap();
    c.before("create", |log| {
        log.push("before 2");
        Ok(())
    })
    .unwrap();
    c.after("create", |log| {
        log.push("after 2");
        Ok(())
    })
    .unwrap();
    let mut log = Log::new();
    assert!(c.run("create", &mut log, step).unwrap());
    assert_eq!(
        log,
        ["before 1", "in", "before 2", "create", "out", "after 1", "after 2"]
    );
}

#[test]
fn an_abort_ends_the_run_and_closes_the_around_callbacks() {
    let mut c = callbacks();
    c.around("create", |log, rest| {
        rest(log)?;
        log.push("out");
        Ok(())
    })
    .unwrap();
    c.before("create", |_| Err(Stop::Abort)).unwrap();
    c.after("create", |log| {
        log.push("after");
        Ok(())
    })
    .unwrap();
    let mut log = Log::new();
    assert!(!c.run("create", &mut log, step).unwrap());
    assert_eq!(log, ["out"]);
}

#[test]
fn a_false_step_skips_the_after_callbacks_and_an_error_is_returned() {
    let mut c = callbacks();
    c.after("create", |log| {
        log.push("after");
        Ok(())
    })
    .unwrap();
    let mut log = Log::new();
    assert!(!c.run("create", &mut log, |_| Ok(false)).unwrap());
    assert!(log.is_empty());

    c.before("create", |_| Err(Error::Deadlock.into())).unwrap();
    let failed = c.run("create", &mut log, step);
    assert!(matches!(failed, Err(Error::Deadlock)));
    assert!(log.is_empty());
}

#[test]
fn a_step_takes_only_the_kinds_it_was_defined_with() {
    let mut c = callbacks();
    c.define_only("initialize", &[Kind::After]);
    assert!(c.responds_to("after_initialize"));
    assert!(!c.responds_to("before_initialize"));
    assert!(!c.responds_to("before_destroy"));
    assert!(c.after("initialize", |_| Ok(())).is_ok());
    let refused = c.before("initialize", |_| Ok(()));
    assert!(matches!(refused, Err(Error::NoMethod { name, .. }) if name == "before_initialize"));
    let mut log = Log::new();
    assert!(matches!(
        c.run("destroy", &mut log, step),
        Err(Error::NoMethod { .. })
    ));
}
