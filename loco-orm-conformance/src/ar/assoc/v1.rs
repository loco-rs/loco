//! Models of unit V1 (D102): the Rails models of `validations/uniqueness_validation_test.rb`
//! and the context rows of `validations_test.rb`, one static model per validation variation
//! (D96 ruling 7). Rails' `Topic.validates_uniqueness_of(:title)` is `UniqTopic`; the models
//! that Rails makes STI subclasses of `Topic` carry the `type` column as a `scope` of their
//! rule (the STI condition Rails adds to the query), and the caller sets it.
#![allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]

use loco_orm::prelude::*;

/// `Topic.validates_uniqueness_of(:title)`.
#[model(table_name = "topics")]
pub struct UniqTopic {
    pub id: Id<UniqTopic>,
    #[validate(uniqueness)]
    pub title: Option<String>,
    pub author_name: Option<String>,
    pub content: Option<String>,
    pub parent_id: Option<i32>,
}

/// `Topic.validates_uniqueness_of(:title, case_sensitive: true, allow_nil: true)`.
#[model(table_name = "topics")]
pub struct UniqTopicNullOk {
    pub id: Id<UniqTopicNullOk>,
    #[validate(uniqueness(allow_null))]
    pub title: Option<String>,
    pub content: Option<String>,
    pub parent_id: Option<i32>,
}

/// `Topic.validates_uniqueness_of(:author_email_address)`.
#[model(table_name = "topics")]
pub struct UniqEmailTopic {
    pub id: Id<UniqEmailTopic>,
    #[validate(uniqueness)]
    pub author_email_address: Option<String>,
}

/// `Topic` as the owner of the replies below: `has_many :replies, foreign_key: "parent_id"`.
#[model(table_name = "topics")]
#[has_many(replies: UniqReply, foreign_key = parent_id)]
#[has_many(aliased_replies: UniqReplyAliased, foreign_key = parent_id)]
#[has_many(topic_replies: UniqReplyTopic, foreign_key = parent_id)]
#[has_many(scoped_replies: UniqReplyScoped, foreign_key = parent_id)]
pub struct RepliedTopic {
    pub id: Id<RepliedTopic>,
    pub title: Option<String>,
}

/// `Reply.validates_uniqueness_of(:content, scope: "parent_id")` (also `scope: :topic`).
#[model(table_name = "topics")]
#[belongs_to(topic: RepliedTopic, foreign_key = parent_id)]
pub struct UniqReply {
    pub id: Id<UniqReply>,
    pub title: Option<String>,
    #[validate(uniqueness(scope = parent_id))]
    pub content: Option<String>,
    pub parent_id: Option<Id<RepliedTopic>>,
}

/// `Reply.validates_uniqueness_of(:new_content, scope: :new_parent_id)`: the rule is on the columns
/// the aliases name.
#[model(
    table_name = "topics",
    alias_attribute(new_content = "content", new_parent_id = "parent_id")
)]
#[belongs_to(topic: RepliedTopic, foreign_key = parent_id)]
pub struct UniqReplyAliased {
    pub id: Id<UniqReplyAliased>,
    pub title: Option<String>,
    #[validate(uniqueness(scope = parent_id))]
    pub content: Option<String>,
    pub parent_id: Option<Id<RepliedTopic>>,
}

/// `Topic.alias_attribute :new_title, :title; Topic.validates_uniqueness_of(:new_title)`.
#[model(table_name = "topics", alias_attribute(new_title = "title"))]
pub struct UniqAliasedTopic {
    pub id: Id<UniqAliasedTopic>,
    #[validate(uniqueness)]
    pub title: Option<String>,
}

/// `Reply.validates_uniqueness_of(:topic)`: the foreign key `parent_id`.
#[model(table_name = "topics")]
#[belongs_to(topic: RepliedTopic, foreign_key = parent_id)]
pub struct UniqReplyTopic {
    pub id: Id<UniqReplyTopic>,
    pub title: Option<String>,
    pub content: Option<String>,
    #[validate(uniqueness)]
    pub parent_id: Option<Id<RepliedTopic>>,
}

/// `Reply.validates_uniqueness_of(:author_name, scope: [:author_email_address, :parent_id])`.
#[model(table_name = "topics")]
pub struct UniqReplyScoped {
    pub id: Id<UniqReplyScoped>,
    pub title: Option<String>,
    pub content: Option<String>,
    #[validate(uniqueness(scope = (author_email_address, parent_id)))]
    pub author_name: Option<String>,
    pub author_email_address: Option<String>,
    pub parent_id: Option<Id<RepliedTopic>>,
}

/// The kinds of `topics` the rows below store.
#[db_enum]
pub enum UniqTopicKind {
    #[stored("TopicWithUniqEvent")]
    TopicWithUniqEvent,
    #[stored("CoolTopic")]
    CoolTopic,
}

/// `TopicWithUniqEvent < Topic`: `belongs_to :event, foreign_key: :parent_id`, `validates :event,
/// uniqueness: true`, which checks the key.
#[model(table_name = "topics", sti(column = type_, kinds = [UniqTopicKind::TopicWithUniqEvent]))]
#[belongs_to(event: UniqEvent, foreign_key = parent_id)]
pub struct UniqEventTopic {
    pub id: Id<UniqEventTopic>,
    #[validate(uniqueness)]
    pub parent_id: Option<Id<UniqEvent>>,
    #[column(name = "type")]
    pub type_: UniqTopicKind,
}

/// `CoolTopic < Topic` (`validates_uniqueness_of :id`).
#[model(table_name = "topics", sti(column = type_, kinds = [UniqTopicKind::CoolTopic]))]
pub struct CoolTopic {
    #[validate(uniqueness)]
    pub id: Id<CoolTopic>,
    pub title: Option<String>,
    #[column(name = "type")]
    pub type_: UniqTopicKind,
}

/// `TopicWithAfterCreate` (`validates_uniqueness_of :title`; `after_create` saves again,
/// naming the author after the title).
#[model(table_name = "topics", callbacks)]
pub struct UniqAfterCreateTopic {
    pub id: Id<UniqAfterCreateTopic>,
    #[validate(uniqueness)]
    pub title: Option<String>,
    pub author_name: Option<String>,
}

impl Callbacks for UniqAfterCreateTopic {
    async fn after_write<E: Executor>(&self, op: Op, db: &E) -> Result<()> {
        // `after_create :set_author`: `update!(author_name: "#{title} #{id}")`.
        if op == Op::Create {
            let title = self.title.as_deref().unwrap_or_default();
            let author = format!("{title} {}", self.id.get());
            let named = self.clone().change().set(Self::author_name, author);
            named.update_in_hook().on(db).await?;
        }
        Ok(())
    }
}

/// `Event` (`validates_uniqueness_of :title`).
#[model(table_name = "events")]
pub struct UniqEvent {
    pub id: Id<UniqEvent>,
    #[validate(uniqueness)]
    pub title: Option<String>,
}

/// `WarehouseThing` (`validates_uniqueness_of :value`), table `warehouse-things`.
#[model(table_name = "warehouse-things")]
pub struct UniqWarehouseThing {
    pub id: Id<UniqWarehouseThing>,
    #[validate(uniqueness)]
    pub value: Option<i32>,
}

/// `Guid.validates_uniqueness_of :key`: a column that is an SQL keyword.
#[model(table_name = "guids")]
pub struct UniqGuid {
    pub id: Id<UniqGuid>,
    #[validate(uniqueness)]
    #[column(name = "key")]
    pub key_: Option<String>,
}

/// `Essay.validates_uniqueness_of(:name, scope: :writer)`: a polymorphic scope is its two
/// columns.
#[model(table_name = "essays")]
pub struct UniqEssay {
    pub id: Id<UniqEssay>,
    #[validate(uniqueness(scope = (writer_id, writer_type)))]
    pub name: Option<String>,
    pub writer_id: Option<String>,
    pub writer_type: Option<String>,
}

/// The `Author` an essay is written by.
#[model(table_name = "authors")]
pub struct EssayAuthor {
    pub id: Id<EssayAuthor>,
    pub name: String,
}

/// `BigIntTest`: `validates :engines_count, uniqueness: true, inclusion: { in: 0..INT_MAX }`;
/// the column is an `integer`, the field wide enough to hold the value Rails tries.
#[model(table_name = "cars")]
pub struct BigIntTest {
    pub id: Id<BigIntTest>,
    #[validate(uniqueness, inclusion = 0..=2_147_483_647_i64)]
    pub engines_count: Option<i64>,
    #[timestamp(none)]
    pub created_at: Option<NaiveDateTime>,
    #[timestamp(none)]
    pub updated_at: Option<NaiveDateTime>,
}

/// `BigIntReverseTest`: the same rules in the other order.
#[model(table_name = "cars")]
pub struct BigIntReverseTest {
    pub id: Id<BigIntReverseTest>,
    #[validate(inclusion = 0..=2_147_483_647_i64, uniqueness)]
    pub engines_count: Option<i64>,
    #[timestamp(none)]
    pub created_at: Option<NaiveDateTime>,
    #[timestamp(none)]
    pub updated_at: Option<NaiveDateTime>,
}

/// `LessonWithUniqKeyboard`: `belongs_to :keyboard, primary_key: :name, foreign_key: :name` and
/// `validates_uniqueness_of :keyboard`, which checks the foreign key.
#[model(table_name = "lessons")]
#[belongs_to(keyboard: LessonKeyboard, foreign_key = name, primary_key = name)]
pub struct LessonWithUniqKeyboard {
    pub id: Id<LessonWithUniqKeyboard>,
    #[validate(uniqueness)]
    pub name: Option<String>,
}

/// The `Keyboard` a lesson names.
#[model(table_name = "keyboards")]
pub struct LessonKeyboard {
    #[primary_key]
    pub key_number: i64,
    pub name: Option<String>,
}

/// `UuidValidatingItem` (`validates_uniqueness_of :uuid`), a model keyed by a uuid.
#[model(table_name = "uuid_items")]
pub struct UuidValidatingItem {
    #[primary_key]
    #[validate(uniqueness)]
    pub uuid: Uuid,
    pub title: Option<String>,
}

/// `UuidItem`, without a rule.
#[model(table_name = "uuid_items")]
pub struct UuidItem {
    #[primary_key]
    pub uuid: Uuid,
    pub title: Option<String>,
}

/// `WrongReply` with its `on:` contexts (`reply.rb`): `title_is_wrong_create` runs on create,
/// `check_wrong_update` on update, `check_author_name_is_secret` in `:special_case`;
/// `check_empty_title` and `errors_on_empty_content` always.
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#[model(table_name = "topics")]
pub struct ContextReply {
    pub id: Id<ContextReply>,
    #[validate(presence(message = "Empty"))]
    #[validate(custom = not_wrong_create, on = create)]
    #[validate(custom = not_wrong_update, on = update)]
    pub title: Option<String>,
    #[validate(presence(message = "Invalid"), custom = is_secret, on = special_case)]
    pub author_name: Option<String>,
    #[validate(presence(message = "Empty"))]
    pub content: Option<String>,
}

fn not_wrong_create(title: &String) -> std::result::Result<(), String> {
    if title == "Wrong Create" {
        Err("is Wrong Create".to_owned())
    } else {
        Ok(())
    }
}

fn not_wrong_update(title: &String) -> std::result::Result<(), String> {
    if title == "Wrong Update" {
        Err("is Wrong Update".to_owned())
    } else {
        Ok(())
    }
}

fn is_secret(name: &String) -> std::result::Result<(), String> {
    if name == "secret" {
        Ok(())
    } else {
        Err("Invalid".to_owned())
    }
}

/// `Interest.validates_presence_of(:topic, on: :required_name)`.
#[model(table_name = "interests")]
pub struct ContextInterest {
    pub id: Id<ContextInterest>,
    #[validate(presence, on = required_name)]
    pub topic: Option<String>,
}

/// `Topic.validates_uniqueness_of(:title, scope: :author_name)`.
#[model(table_name = "topics")]
pub struct UniqReplyScopedTitle {
    pub id: Id<UniqReplyScopedTitle>,
    #[validate(uniqueness(scope = author_name))]
    pub title: Option<String>,
    pub author_name: Option<String>,
    pub content: Option<String>,
}

/// `Topic.validates_uniqueness_of(:title, case_sensitive: false)`.
#[model(table_name = "topics")]
pub struct UniqTopicCi {
    pub id: Id<UniqTopicCi>,
    #[validate(uniqueness(case_insensitive))]
    pub title: Option<String>,
}

/// `Topic.validates_uniqueness_of(:title, :parent_id, case_sensitive: false, allow_nil: true)`.
#[model(table_name = "topics")]
pub struct UniqTopicCiNullOk {
    pub id: Id<UniqTopicCiNullOk>,
    #[validate(uniqueness(case_insensitive, allow_null))]
    pub title: Option<String>,
    pub content: Option<String>,
    #[validate(uniqueness(case_insensitive, allow_null))]
    pub parent_id: Option<i32>,
}
