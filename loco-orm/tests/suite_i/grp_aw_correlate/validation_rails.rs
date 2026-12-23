//! Validation options that follow `ActiveModel`: none of these needs a database.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::cell::RefCell;

use loco_orm::prelude::*;

thread_local! {
    static HISTORY: RefCell<Vec<&'static str>> = const { RefCell::new(Vec::new()) };
}

fn log(event: &'static str) {
    HISTORY.with_borrow_mut(|h| h.push(event));
}

fn history() -> Vec<&'static str> {
    HISTORY.with_borrow_mut(std::mem::take)
}

#[model(table_name = "vr_docs", callbacks, contexts = [publish, archive])]
pub struct Doc {
    id: Id<Doc>,
    title: Option<String>,
}

impl Callbacks for Doc {
    fn callbacks(chain: &mut Chain<Self>) {
        chain
            .before_validation_on(DocContext::Publish, |_| {
                log("publish");
                Ok(())
            })
            .before_validation_on([DocContext::Publish, DocContext::Archive], |_| {
                log("either");
                Ok(())
            })
            .before_validation_except_on(DocContext::Archive, |_| {
                log("not archive");
                Ok(())
            })
            .validate_on(Op::Create, |_, _| log("create"))
            .validate_except_on(Op::Create, |_, _| log("not create"))
            .after_validation_on(DocContext::Archive, |_| {
                log("after archive");
                Ok(())
            })
            .after_validation_except_on([DocContext::Publish, DocContext::Archive], |_| {
                log("after neither");
                Ok(())
            });
    }
}

#[test]
fn validation_callbacks_take_contexts() {
    let doc = || Doc::new().set(Doc::title, "t");
    doc().validate().unwrap();
    assert_eq!(history(), ["not archive", "create", "after neither"]);
    doc().context(DocContext::Publish).validate().unwrap();
    assert_eq!(
        history(),
        ["publish", "either", "not archive", "not create"]
    );
    doc().context(DocContext::Archive).validate().unwrap();
    assert_eq!(history(), ["either", "not create", "after archive"]);
}
