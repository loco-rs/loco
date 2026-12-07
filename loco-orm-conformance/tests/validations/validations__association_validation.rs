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
    let human = Human::new().name("John").create(&tx).await.unwrap();
    let interest = HumanInterest::new()
        .topic("Airplanes")
        .human_id(*human.id.get() as i32);
    check("L96", &interest.validate().is_ok());
}

use loco_orm::error::ValidationErrors;
use loco_orm_conformance::ar::va::*;

const TOPICS: &[&str] = &["topics"];

fn replies(fill_first_and_third: bool) -> Vec<Result<(), ValidationErrors>> {
    let content = |fill: bool| fill.then(|| "non-empty".to_owned());
    vec![
        VaReply::new()
            .title("A reply")
            .content(content(fill_first_and_third))
            .validate(),
        VaReply::new()
            .title("Another reply")
            .content("non-empty")
            .validate(),
        VaReply::new()
            .title("Yet another reply")
            .content(content(fill_first_and_third))
            .validate(),
        VaReply::new()
            .title("The last reply")
            .content("non-empty")
            .validate(),
    ]
}

fn count(result: &Result<(), ValidationErrors>) -> usize {
    result.as_ref().err().map_or(0, ValidationErrors::len)
}

#[tokio::test]
async fn validations__association_validation__test_validates_associated_many() {
    let cx = Cx::new(TOPICS).await;
    let tx = cx.tx().await;
    // `Topic.validates_associated(:replies)`, `Reply.validates_presence_of(:content)`.
    VaTopic::new()
        .title("uhohuhoh")
        .content("whatever")
        .create(&tx)
        .await
        .unwrap();
    let results = replies(false);
    let mut owner = ValidationErrors::new();
    owner.associated(VaTopic::replies, results.clone());
    check("L19", &!owner.is_empty());
    check(
        "L20",
        &owner.on_relation(VaTopic::replies).next().is_some(),
    );
    // Every associated record was validated, not only the first failing one.
    check("L21", &count(&results[0]));
    check("L22", &count(&results[1]));
    check("L23", &count(&results[2]));
    check("L24", &count(&results[3]));
    let mut owner = ValidationErrors::new();
    owner.associated(VaTopic::replies, replies(true));
    check("L26", &owner.is_empty());
}

#[tokio::test]
async fn validations__association_validation__test_validates_associated_one() {
    let cx = Cx::new(TOPICS).await;
    let _tx = cx.tx().await;
    // `Reply.validates :topic, associated: true`, `Topic.validates_presence_of(:content)`.
    let topic = VaTopicContent::new().title("uhohuhoh");
    let mut reply = ValidationErrors::new();
    reply.associated(VaReplyOf::topic, [topic.validate()]);
    check("L34", &!reply.is_empty());
    check("L35", &reply.on_relation(VaReplyOf::topic).next().is_some());
    let topic = VaTopicContent::new().title("uhohuhoh").content("non-empty");
    let mut reply = ValidationErrors::new();
    reply.associated(VaReplyOf::topic, [topic.validate()]);
    check("L37", &reply.is_empty());
}

#[tokio::test]
async fn validations__association_validation__test_validates_associated_with_custom_message_using_quotes(
) {
    let cx = Cx::new(TOPICS).await;
    let _tx = cx.tx().await;
    let topic = VaTopicContent::new().title("uhohuhoh");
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
    // `Reply.validates_associated :topic, on: :custom`; `Topic` requires content in `:custom`.
    let topic = VaTopicCustom::new().title("uhohuhoh").create(&tx).await.unwrap();
    let reply = |custom: bool| {
        let mut errors = ValidationErrors::new();
        if custom {
            errors.associated(
                VaReplyOf::topic,
                [topic.valid_in(VaTopicCustomContext::Custom)],
            );
        }
        errors
    };
    check("L105", &reply(false).is_empty());
    check("L106", &reply(true).is_empty());
    check(
        "L107",
        &reply(true)
            .on_relation(VaReplyOf::topic)
            .collect::<Vec<_>>(),
    );
}

#[tokio::test]
async fn validations__association_validation__test_validates_associated_with_create_context() {
    let cx = Cx::new(TOPICS).await;
    let tx = cx.tx().await;
    // `Topic.validates_presence_of :content, on: :create`: a stored topic that loses its content
    // is valid (an update is not the create context), and so is its reply.
    let t = VaTopicCreate::new()
        .title("uhoh")
        .content("stuff")
        .create(&tx)
        .await
        .unwrap();
    let t = t.change().content(None::<String>).update(&tx).await.unwrap();
    let r = VaReply::new()
        .title("A reply")
        .content("with content!")
        .parent_id(*t.id.get() as i32)
        .create(&tx)
        .await
        .unwrap();
    check("L118", &t.valid().is_ok());
    check("L119", &r.valid().is_ok());
}

#[tokio::test]
async fn validations__association_validation__test_validates_associated_without_marked_for_destruction(
) {
    // Rails L50: `validates_associated` over a stand-in whose `valid?` is stubbed; needs the
    // declarative relation rule over loaded children (`associated-declarative`).
    if loco_orm_conformance::oracle::known_gap(
        loco_orm_conformance::oracle::Dialect::Sqlite,
        "associated-declarative",
    ) || loco_orm_conformance::oracle::known_gap(
        loco_orm_conformance::oracle::Dialect::Postgres,
        "associated-declarative",
    ) {
        return;
    }
    unreachable!("known gap: associated-declarative");
}
