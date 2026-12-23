//! `validations/inclusion_validation_test.rb`.

use loco_orm_conformance::prelude::*;

/// `Topic.validates_inclusion_of(:title, within: %w( a b c d e f g ))`.
#[model(primary_key = none)]
struct TopicWithin {
    #[validate(inclusion = ["a", "b", "c", "d", "e", "f", "g"].map(str::to_owned))]
    title: Option<String>,
    content: Option<String>,
}

#[tokio::test]
async fn am__validations__inclusion_validation__test_validates_inclusion_of_with_within_option() {
    let _cx = Cx::active_model().await;
    let topic = |title: &str| {
        TopicWithin::new()
            .set(TopicWithin::title, title)
            .set(TopicWithin::content, "abc")
            .validate()
    };
    let t = topic("a");
    check_errors("L122", &t);
    check("L122", &t.is_ok());

    let t = topic("uhoh");
    check_errors("L125", &t);
    check("L125", &t.is_err());
    check("L126", &!t.unwrap_err().on(TopicWithin::title).is_empty());
}
