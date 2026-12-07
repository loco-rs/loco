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

/// The four replies of `test_validates_associated_many`; the first and third have no content
/// unless `$fill`.
macro_rules! replies {
    ($fill:expr) => {{
        let content = |fill: bool| fill.then(|| "non-empty".to_owned());
        [
            VaReply::new().title("A reply").content(content($fill)),
            VaReply::new().title("Another reply").content("non-empty"),
            VaReply::new().title("Yet another reply").content(content($fill)),
            VaReply::new().title("The last reply").content("non-empty"),
        ]
    }};
}

/// `reply.errors.count` after the owner was validated.
fn count(reply: &impl loco_orm::validate::Valid) -> usize {
    reply.__valid().err().map_or(0, |e| e.len())
}

#[tokio::test]
async fn validations__association_validation__test_validates_associated_many() {
    let _cx = Cx::new(&[]).await;
    // `Topic.validates_associated(:replies)` is a `has_many` (it validates its children),
    // `Reply.validates_presence_of(:content)`; `t.replies << [..]` is the slice held.
    let topic = || VaTopic::new().title("uhohuhoh").content("whatever");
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
    check("L21", &count(&held[0]));
    check("L22", &count(&held[1]));
    check("L23", &count(&held[2]));
    check("L24", &count(&held[3]));
    let filled = replies!(true);
    check("L26", &topic().validate_children(VaTopic::replies.holding(&filled)).is_ok());
}

#[tokio::test]
async fn validations__association_validation__test_validates_associated_one() {
    let _cx = Cx::new(&[]).await;
    // `Reply.validates :topic, associated: true` (`belongs_to .., validate`),
    // `Topic.validates_presence_of(:content)`.
    let reply = || VaReplyOf::new().title("A reply").content("with content!");
    let bare = [VaTopicContent::new().title("uhohuhoh")];
    let errors = reply().validate_children(VaReplyOf::topic.holding(&bare));
    check("L34", &errors.is_err());
    check(
        "L35",
        &errors
            .as_ref()
            .err()
            .is_some_and(|e| e.on_relation(VaReplyOf::topic).next().is_some()),
    );
    let filled = [VaTopicContent::new().title("uhohuhoh").content("non-empty")];
    check("L37", &reply().validate_children(VaReplyOf::topic.holding(&filled)).is_ok());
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
