//! Unit VA (D221): models of the validation remainders (`validations/*` rows that wait on
//! `validates_associated`, `validates_size_of`, `unique(conditions)`, `valid()` and `validators`).
//! One static model per Rails `Topic.validates_..` variation (D96 ruling 7).
#![allow(missing_docs)]

use loco_orm::prelude::*;

/// `Topic`: `has_many :replies, foreign_key: "parent_id"`, `validates_associated :replies`
/// (checked by `ValidationErrors::associated`); no rule of its own.
#[model(table_name = "topics")]
#[has_many(replies: VaReply, foreign_key = parent_id)]
pub struct VaTopic {
    pub id: Id<VaTopic>,
    pub title: Option<String>,
    pub content: Option<String>,
}

/// `Topic` with the `autosave: true` its `has_many :replies` has in Rails, which a mark for destruction
/// needs to count.
#[model(table_name = "topics")]
#[has_many(replies: VaReply, foreign_key = parent_id, autosave)]
pub struct VaTopicSaving {
    pub id: Id<VaTopicSaving>,
    pub title: Option<String>,
}

/// `Topic.validates_presence_of(:content)`.
#[model(table_name = "topics")]
pub struct VaTopicContent {
    pub id: Id<VaTopicContent>,
    pub title: Option<String>,
    #[validate(presence)]
    pub content: Option<String>,
}

/// `Topic.validates_presence_of :content, on: :custom`.
#[model(table_name = "topics")]
pub struct VaTopicCustom {
    pub id: Id<VaTopicCustom>,
    pub title: Option<String>,
    #[validate(presence, on = custom)]
    pub content: Option<String>,
}

/// `Topic.validates_presence_of :content, on: :create`.
#[model(table_name = "topics")]
pub struct VaTopicCreate {
    pub id: Id<VaTopicCreate>,
    pub title: Option<String>,
    #[validate(presence, on = create)]
    pub content: Option<String>,
}

/// `Reply.validates_presence_of(:content)`.
#[model(table_name = "topics")]
pub struct VaReply {
    pub id: Id<VaReply>,
    pub title: Option<String>,
    #[validate(presence)]
    pub content: Option<String>,
    pub parent_id: Option<i32>,
}

/// `Reply` over `topics` with `belongs_to :topic` (the target of `validates_associated :topic`).
#[model(table_name = "topics")]
#[belongs_to(topic: VaTopicContent, foreign_key = parent_id, validate)]
pub struct VaReplyOf {
    pub id: Id<VaReplyOf>,
    pub title: Option<String>,
    pub content: Option<String>,
    pub parent_id: Option<Id<VaTopicContent>>,
}

/// `Owner.validates_size_of :pets, minimum: 1`.
#[model(table_name = "owners")]
#[has_many(pets: VaPet, foreign_key = owner_id, size(min = 1))]
pub struct VaOwner {
    #[primary_key]
    pub owner_id: Id<VaOwner>,
    pub name: Option<String>,
}

/// `Owner.validates_size_of :pets, within: 1..2`.
#[model(table_name = "owners")]
#[has_many(pets: VaPet, foreign_key = owner_id, size(min = 1, max = 2))]
pub struct VaOwnerWithin {
    #[primary_key]
    pub owner_id: Id<VaOwnerWithin>,
    pub name: Option<String>,
}

/// `Pet`: `belongs_to :owner`.
#[model(table_name = "pets")]
#[belongs_to(owner: VaOwner, foreign_key = owner_id)]
pub struct VaPet {
    #[primary_key]
    pub pet_id: Id<VaPet>,
    pub name: Option<String>,
    pub owner_id: Option<Id<VaOwner>>,
    #[timestamp(created)]
    pub created_at: NaiveDateTime,
    #[timestamp(updated)]
    pub updated_at: NaiveDateTime,
}

/// `Interest`, no rules.
#[model(table_name = "interests")]
pub struct VaInterest {
    pub id: Id<VaInterest>,
    pub topic: Option<String>,
}

/// `Interest.validates_presence_of(:topic)`.
#[model(table_name = "interests")]
pub struct VaInterestRequired {
    pub id: Id<VaInterestRequired>,
    #[validate(presence)]
    pub topic: Option<String>,
}

/// `Topic.validates_uniqueness_of :title, message: "custom"`.
#[model(table_name = "topics")]
pub struct VaMsgTopic {
    pub id: Id<VaMsgTopic>,
    #[validate(uniqueness(message = "custom"))]
    pub title: Option<String>,
}

/// `Topic.validates_uniqueness_of :title, conditions: -> { where(approved: true) }`.
#[model(table_name = "topics")]
pub struct VaCondTopic {
    pub id: Id<VaCondTopic>,
    #[validate(uniqueness(conditions = approved_only))]
    pub title: Option<String>,
    pub approved: Option<bool>,
}

fn approved_only(_: &Draft<'_, VaCondTopic>) -> Cond<VaCondTopic> {
    VaCondTopic::approved.eq(true)
}

/// `Topic.validates_uniqueness_of :title, conditions: ->(record) { where(written_on: the day) }`.
#[model(table_name = "topics")]
pub struct VaDayTopic {
    pub id: Id<VaDayTopic>,
    #[validate(uniqueness(conditions = same_day))]
    pub title: Option<String>,
    pub written_on: Option<NaiveDateTime>,
}

fn same_day(record: &Draft<'_, VaDayTopic>) -> Cond<VaDayTopic> {
    let day = record
        .get(VaDayTopic::written_on)
        .map(|at| at.date())
        .unwrap_or_default();
    VaDayTopic::written_on.between(
        day.and_hms_opt(0, 0, 0).unwrap_or_default(),
        day.and_hms_micro_opt(23, 59, 59, 999_999)
            .unwrap_or_default(),
    )
}

/// `Parrot.validates_presence_of :name`.
#[model(table_name = "parrots")]
pub struct VaParrot {
    pub id: Id<VaParrot>,
    #[validate(presence)]
    pub name: Option<String>,
}

/// `Company.validates_presence_of :name`.
#[model(table_name = "companies")]
pub struct VaCompany {
    pub id: Id<VaCompany>,
    #[validate(presence)]
    pub name: Option<String>,
}

/// `Subscriber` (`subscriber.rb`), keyed on `nick`.
#[model(table_name = "subscribers")]
pub struct Subscriber {
    #[primary_key]
    pub nick: String,
    pub name: Option<String>,
}
