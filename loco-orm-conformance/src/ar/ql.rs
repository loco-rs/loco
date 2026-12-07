//! Unit QL (D230): models of the query-log, annotate, statement-cache and index-aware
//! uniqueness rows. One static model per Rails `Topic.validates_uniqueness_of(..)` variation
//! (D96 ruling 7).
#![allow(missing_docs)]

use loco_orm::prelude::*;

/// `Topic.validates_uniqueness_of(:title)`.
#[model(table = "topics")]
pub struct QlTopic {
    pub id: Id<QlTopic>,
    #[validate(unique)]
    pub title: Option<String>,
    pub author_name: Option<String>,
    pub content: Option<String>,
}

/// `Topic.validates_uniqueness_of(:title, conditions: -> { where.not(author_name: nil) })`.
#[model(table = "topics")]
pub struct QlTopicConditions {
    pub id: Id<QlTopicConditions>,
    #[validate(unique(conditions = named_author))]
    pub title: Option<String>,
    pub author_name: Option<String>,
}

fn named_author(_: &Draft<'_, QlTopicConditions>) -> Cond<QlTopicConditions> {
    QlTopicConditions::author_name.is_not_null()
}

/// `Topic.validates_uniqueness_of(:title, case_sensitive: true)`.
#[model(table = "topics")]
pub struct QlTopicCaseSensitive {
    pub id: Id<QlTopicCaseSensitive>,
    #[validate(unique(case_sensitive))]
    pub title: Option<String>,
    pub author_name: Option<String>,
}

/// `Topic.validates_uniqueness_of(:title, scope: :author_name)`.
#[model(table = "topics")]
pub struct QlTopicScoped {
    pub id: Id<QlTopicScoped>,
    #[validate(unique(scope = author_name))]
    pub title: Option<String>,
    pub author_name: Option<String>,
    pub content: Option<String>,
}

/// `Event`: the row `TopicWithEvent` points at through `parent_id`.
#[model(table = "events")]
pub struct QlEvent {
    pub id: Id<QlEvent>,
    pub title: Option<String>,
}

/// `TopicWithEvent.validates_uniqueness_of(:event)`: the association is its foreign key,
/// `parent_id`, which Rails' `resolve_attributes` also swaps in.
#[model(table = "topics")]
pub struct QlTopicWithEvent {
    pub id: Id<QlTopicWithEvent>,
    #[validate(unique)]
    pub parent_id: Option<i32>,
    pub content: Option<String>,
}

/// `Post.select(:id)`: a record loaded with only its key (`annotate_test.rb`).
#[model(table = "posts")]
pub struct QlPost {
    pub id: Id<QlPost>,
}
crate::ser_model!(QlPost);

/// `Liquid` (`liquid.rb`): `has_many :molecules`.
#[model(table = "liquid")]
#[has_many(molecules: QlMolecule, foreign_key = liquid_id)]
pub struct QlLiquid {
    pub id: Id<QlLiquid>,
    pub name: Option<String>,
}

/// `Molecule`: `has_many :electrons`.
#[model(table = "molecules")]
#[has_many(electrons: QlElectron, foreign_key = molecule_id)]
pub struct QlMolecule {
    pub id: Id<QlMolecule>,
    pub liquid_id: Option<i32>,
    pub name: Option<String>,
}

/// `Electron`.
#[model(table = "electrons")]
pub struct QlElectron {
    pub id: Id<QlElectron>,
    pub molecule_id: Option<i32>,
    pub name: Option<String>,
}
