//! `validations/length_validation_test.rb`.

use loco_orm::error::ValidationErrors;
use loco_orm_conformance::prelude::*;

/// `Topic.validates_length_of :title, maximum: 5`. Rails adds the rule to the class in the test and
/// clears it afterwards; here each set of rules is a struct of its own.
#[model(primary_key = none)]
struct TopicMaximum {
    #[validate(length(maximum = 5))]
    title: Option<String>,
    content: Option<String>,
}

/// `t.errors[:title]`.
fn on_title(r: &Result<(), ValidationErrors>) -> Vec<&str> {
    r.as_ref()
        .err()
        .map(|e| e.on(TopicMaximum::title).to_vec())
        .unwrap_or_default()
}

#[tokio::test]
async fn am__validations__length_validation__test_validates_length_of_using_maximum() {
    let _cx = Cx::active_model().await;
    let topic = |title: &str| {
        TopicMaximum::new()
            .set(TopicMaximum::title, title)
            .set(TopicMaximum::content, "whatever")
            .validate()
    };
    // `check_errors` compares what `valid?` left in `errors`: attribute, type, message, order.
    let t = topic("valid");
    check_errors("L73", &t);
    check("L73", &t.is_ok());

    let t = topic("notvalid");
    check_errors("L76", &t);
    check("L76", &t.is_err());
    check("L77", &!on_title(&t).is_empty());
    check("L78", &on_title(&t));

    let t = topic("");
    check_errors("L81", &t);
    check("L81", &t.is_ok());
}
