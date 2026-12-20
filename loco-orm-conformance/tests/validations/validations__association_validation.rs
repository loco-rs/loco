//! `validations/association_validation_test.rb`.

use loco_orm_conformance::ar::*;
use loco_orm_conformance::models::Human;
use loco_orm_conformance::prelude::*;

const FIXTURES: &[&str] = &["humans", "interests"];

#[tokio::test]
async fn validations__association_validation__test_validates_presence_of_belongs_to_association_existing_parent(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `human.interests.build(topic: "Airplanes")` carries the parent's key; the belongs_to
    // is present when its key is.
    let human = Human::new()
        .set(Human::name, "John")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let interest = HumanInterest::new()
        .set(HumanInterest::topic, "Airplanes")
        .set(
            HumanInterest::human_id,
            i32::try_from(*human.id.get()).unwrap(),
        );
    check("L96", &interest.validate().is_ok());
}

use loco_orm::error::ValidationErrors;
use loco_orm::validate::Context;
use loco_orm_conformance::ar::va::*;
use loco_orm_conformance::ar::vi::{AlwaysValidReply, ViCreateReply, ViReply, ViReplyContext};

const TOPICS: &[&str] = &["topics"];

/// The four replies of `test_validates_associated_many`; the first and third have no content
/// unless `$fill`.
macro_rules! replies {
    ($fill:expr) => {{
        let content = |fill: bool| fill.then(|| "non-empty".to_owned());
        [
            VaReply::new()
                .set(VaReply::title, "A reply")
                .set(VaReply::content, content($fill)),
            VaReply::new()
                .set(VaReply::title, "Another reply")
                .set(VaReply::content, "non-empty"),
            VaReply::new()
                .set(VaReply::title, "Yet another reply")
                .set(VaReply::content, content($fill)),
            VaReply::new()
                .set(VaReply::title, "The last reply")
                .set(VaReply::content, "non-empty"),
        ]
    }};
}

/// `reply.errors.count` after the owner was validated.
macro_rules! count {
    ($reply:expr) => {
        $reply.validate().err().map_or(0, |e| e.len())
    };
}

#[tokio::test]
async fn validations__association_validation__test_validates_associated_many() {
    let _cx = Cx::new(&[]).await;
    // `Topic.validates_associated(:replies)` is a `has_many` (it validates its children),
    // `Reply.validates_presence_of(:content)`; `t.replies << [..]` is the slice held.
    let topic = || {
        VaTopic::new()
            .set(VaTopic::title, "uhohuhoh")
            .set(VaTopic::content, "whatever")
    };
    let held = replies!(false);
    let errors = topic().validate_children(VaTopic::replies.holding(&held));
    check("L19", &errors.is_err());
    check(
        "L20",
        &errors
            .as_ref()
            .err()
            .is_some_and(|e| e.on_relation(VaTopic::replies).next().is_some()),
    );
    // Every associated record was validated, not only the first failing one.
    check("L21", &count!(held[0]));
    check("L22", &count!(held[1]));
    check("L23", &count!(held[2]));
    check("L24", &count!(held[3]));
    let filled = replies!(true);
    check(
        "L26",
        &topic()
            .validate_children(VaTopic::replies.holding(&filled))
            .is_ok(),
    );
}

#[tokio::test]
async fn validations__association_validation__test_validates_associated_one() {
    let _cx = Cx::new(&[]).await;
    // `Reply.validates :topic, associated: true` (`belongs_to .., validate`),
    // `Topic.validates_presence_of(:content)`.
    let reply = || {
        VaReplyOf::new()
            .set(VaReplyOf::title, "A reply")
            .set(VaReplyOf::content, "with content!")
    };
    let bare = [VaTopicContent::new().set(VaTopicContent::title, "uhohuhoh")];
    let errors = reply().validate_children(VaReplyOf::topic.holding(&bare));
    check("L34", &errors.is_err());
    check(
        "L35",
        &errors
            .as_ref()
            .err()
            .is_some_and(|e| e.on_relation(VaReplyOf::topic).next().is_some()),
    );
    let filled = [VaTopicContent::new()
        .set(VaTopicContent::title, "uhohuhoh")
        .set(VaTopicContent::content, "non-empty")];
    check(
        "L37",
        &reply()
            .validate_children(VaReplyOf::topic.holding(&filled))
            .is_ok(),
    );
}

#[tokio::test]
async fn validations__association_validation__test_validates_associated_with_custom_message_using_quotes(
) {
    let cx = Cx::new(TOPICS).await;
    let _tx = cx.tx().await;
    let topic = VaTopicContent::new().set(VaTopicContent::title, "uhohuhoh");
    let mut reply = ValidationErrors::new();
    reply.associated_with(
        VaReplyOf::topic,
        [topic.validate()],
        "This string contains 'single' and \"double\" quotes",
    );
    check(
        "L68",
        &reply.on_relation(VaReplyOf::topic).collect::<Vec<_>>(),
    );
}

#[tokio::test]
async fn validations__association_validation__test_validates_associated_with_custom_context() {
    let cx = Cx::new(TOPICS).await;
    let tx = cx.tx().await;
    // `Reply.validates_associated :topic, on: :custom`; `Topic.validates_presence_of :content, on: :custom`
    let reply = ViReply::new()
        .set(ViReply::title, "A reply")
        .set(ViReply::content, "with content!")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let topic = VaTopicCustom::new()
        .set(VaTopicCustom::title, "uhohuhoh")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let held = [topic];
    let check_topic = || ViReply::topic.holding(&held).on(ViReplyContext::Custom);
    check("L105", &reply.valid_with(check_topic()).is_ok());
    let errors = reply.valid_in_with(ViReplyContext::Custom, check_topic());
    check("L106", &errors.is_ok());
    check(
        "L107",
        &errors
            .unwrap_err()
            .on_relation(ViReply::topic)
            .collect::<Vec<_>>(),
    );
}

#[tokio::test]
async fn validations__association_validation__test_validates_associated_with_create_context() {
    let cx = Cx::new(TOPICS).await;
    let tx = cx.tx().await;
    // `Reply.validates_associated :topic, on: :create`; `Topic.validates_presence_of :content, on: :create`
    let topic = VaTopicCreate::new()
        .set(VaTopicCreate::title, "uhoh")
        .set(VaTopicCreate::content, "stuff")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let topic = topic
        .change()
        .set(VaTopicCreate::content, None::<String>)
        .update()
        .on(&tx)
        .await
        .unwrap();
    // `t.replies.create(..)`: the stored reply is validated in the update context; the topic's
    // `on: :create` rule does not run, and `:create` is not passed along to it.
    let reply = ViCreateReply::new()
        .set(ViCreateReply::title, "A reply")
        .set(ViCreateReply::content, "with content!")
        .set(ViCreateReply::parent_id, topic.id)
        .create()
        .on(&tx)
        .await
        .unwrap();
    check("L118", &topic.valid_without_queries().is_ok());
    let held = [topic];
    check(
        "L119",
        &reply
            .valid_with(ViCreateReply::topic.holding(&held).on(Context::Create))
            .is_ok(),
    );
}

#[tokio::test]
async fn validations__association_validation__test_validates_associated_without_marked_for_destruction(
) {
    let _cx = Cx::new(&[]).await;
    // `Topic.validates_associated(:replies)` over a `replies` that answers an object with a
    // stubbed `valid?` (the caller's own `Valid` type)
    let held = [AlwaysValidReply];
    let topic = VaTopic::new();
    check(
        "L59",
        &topic
            .validate_children(VaTopic::replies.holding(&held))
            .is_ok(),
    );
}

/// `human.interests.build(topic: "Airplanes")` on a new `Human`: the inverse sets the child's
/// parent, so `Interest.validates_presence_of :human` holds before either row exists.
#[tokio::test]
async fn validations__association_validation__test_validates_presence_of_belongs_to_association_parent_is_new_record(
) {
    let cx = Cx::new(&["humans", "interests"]).await;
    let _tx = cx.tx().await;
    let graph = loco_orm::Graph::create(
        loco_orm_conformance::ar::dt::DtHuman::new()
            .set(loco_orm_conformance::ar::dt::DtHuman::name, "John"),
    )
    .has_many(
        loco_orm_conformance::ar::dt::DtHuman::interests,
        loco_orm_conformance::ar::dt::DtInterest::new()
            .set(loco_orm_conformance::ar::dt::DtInterest::topic, "Airplanes"),
    );
    let valid = graph.validate().is_ok_and(|()| true);
    check("L87", &valid);
}
