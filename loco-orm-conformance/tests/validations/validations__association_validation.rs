//! `validations/association_validation_test.rb`.

use loco_orm_conformance::ar::*;
use loco_orm_conformance::models::Human;
use loco_orm_conformance::oracle::check_held;
use loco_orm_conformance::prelude::*;

const FIXTURES: &[&str] = &["humans", "interests"];

/// `Human` with `has_many :interests`.
#[model(table_name = "humans")]
#[has_many(interests: PresentHumanInterest, foreign_key = human_id, inverse_of = human)]
pub struct InterestedHuman {
    pub id: Id<InterestedHuman>,
    pub name: Option<String>,
}

/// `Interest` with `validates_presence_of(:human)`: the `belongs_to` is present when its key is.
#[model(table_name = "interests")]
#[belongs_to(human: InterestedHuman, foreign_key = human_id, inverse_of = interests)]
pub struct PresentHumanInterest {
    pub id: Id<PresentHumanInterest>,
    pub topic: Option<String>,
    #[validate(presence)]
    pub human_id: Option<Id<InterestedHuman>>,
}

#[tokio::test]
async fn validations__association_validation__test_validates_presence_of_belongs_to_association_existing_parent(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let human = InterestedHuman::new()
        .set(InterestedHuman::name, "John")
        .create()
        .on(&tx)
        .await
        .unwrap();
    // `human.interests.build(topic: "Airplanes")`
    let interest = human
        .assoc(InterestedHuman::interests)
        .build(PresentHumanInterest::new().set(PresentHumanInterest::topic, "Airplanes"));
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
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    // `Topic.validates_associated(:replies)` is a `has_many` (it validates its children),
    // `Reply.validates_presence_of(:content)`; `t.replies << [..]` is what the graph holds.
    let topic = VaTopic::new()
        .set(VaTopic::title, "uhohuhoh")
        .set(VaTopic::content, "whatever");
    let topic = topic.create().on(&tx).await.unwrap();
    let holding = |replies: [loco_orm::Build<VaReply>; 4]| {
        let [r, r2, r3, r4] = replies;
        Graph::of(&topic)
            .has_many(VaTopic::replies, r)
            .has_many(VaTopic::replies, r2)
            .has_many(VaTopic::replies, r3)
            .has_many(VaTopic::replies, r4)
            .validate()
    };
    let valid = holding(replies!(false));
    check("L19", &valid.is_err());
    let errors = valid.unwrap_err();
    check(
        "L20",
        &errors.on_relation(VaTopic::replies).next().is_some(),
    );
    // Every associated record was validated, not only the first failing one.
    let count = |at| errors.of_child(VaTopic::replies, at).map_or(0, |e| e.len());
    check("L21", &count(0));
    check("L22", &count(1));
    check("L23", &count(2));
    check("L24", &count(3));
    check("L26", &holding(replies!(true)).is_ok());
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
    let tx = cx.tx().await;
    let reply = VaReplyOf::new()
        .set(VaReplyOf::title, "A reply")
        .set(VaReplyOf::content, "with content!")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let topic = [VaTopicContent::new().set(VaTopicContent::title, "uhohuhoh")];
    let checked = reply.valid_with(
        VaReplyOf::topic
            .holding(&topic)
            .message("This string contains 'single' and \"double\" quotes"),
    );
    check_held("L67", &["refute_operator"], checked.is_err());
    check(
        "L68",
        &checked
            .unwrap_err()
            .on_relation(VaReplyOf::topic)
            .collect::<Vec<_>>(),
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
    // The rule is a call, so `create` does not run it: it is run by hand before, in the create context.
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
    // `t.replies.create(..)` validates the reply in the create context, where its rule checks the topic; `:create`
    // is not passed along to the topic, whose `on: :create` rule does not run.
    let new_reply = ViCreateReply::new()
        .set(ViCreateReply::title, "A reply")
        .set(ViCreateReply::content, "with content!")
        .set(ViCreateReply::parent_id, topic.id);
    let held = [topic];
    let created = new_reply.validate_children_in(
        Context::Create,
        ViCreateReply::topic.holding(&held).on(Context::Create),
    );
    check_held("L119#0", &["assert_predicate"], created.is_ok());
    let reply = new_reply.create().on(&tx).await.unwrap();
    check("L118", &held[0].valid_without_queries().is_ok());
    check(
        "L119#0",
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

/// `Reply.validates_presence_of(:topic)` over `belongs_to :topic`.
#[model(table_name = "topics")]
#[belongs_to(topic: VaTopicContent, foreign_key = parent_id, required = always)]
pub struct RequiredTopicReply {
    pub id: Id<RequiredTopicReply>,
    pub title: Option<String>,
    pub content: Option<String>,
    pub parent_id: Option<Id<VaTopicContent>>,
}

#[tokio::test]
async fn validations__association_validation__test_validates_associated_missing() {
    let cx = Cx::new(TOPICS).await;
    let tx = cx.tx().await;
    let reply = RequiredTopicReply::new()
        .set(RequiredTopicReply::title, "A reply")
        .set(RequiredTopicReply::content, "with content!");
    // `Reply.create` answers the record with its errors; here the write is refused with them.
    let refused = match reply.clone().create().on(&tx).await {
        Err(Error::Validation(errors)) => Some(errors),
        _ => None,
    };
    check("L74", &refused.is_some());
    let blamed = refused.unwrap();
    let blamed = blamed
        .on_relation(RequiredTopicReply::topic)
        .next()
        .is_some();
    check("L75", &blamed);
    let topic = VaTopicContent::first().on(&tx).await.unwrap().unwrap();
    let reply = reply.set(RequiredTopicReply::topic, &topic);
    check("L78", &reply.validate_with().on(&tx).await.is_ok());
}
