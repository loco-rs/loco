//! Unit A5 (D164): the autosave and nested-attributes rows that were deferred. Models over the
//! Rails fixture tables with the relation options the tests declare (`autosave`, `validate`,
//! `autosave = false`), plus the `has_and_belongs_to_many` collections a `Graph` saves through
//! `Graph::habtm`. STI is the base table (R05): a created `Client` / `Firm` sets `type` itself.
#![allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#![allow(
    clippy::derive_partial_eq_without_eq,
    reason = "derived by the #[model(params)] macro expansion, which this crate cannot change"
)]
#![allow(missing_docs)]

use crate::models::Post;
use loco_orm::prelude::*;

// ---- companies, accounts ------------------------------------------------------------------------

/// `Firm`: `has_many :clients_of_firm` (validated by default), `:unvalidated_clients_of_firm`
/// (`validate: false`), `:clients`, `:accounts`, `:unautosaved_accounts` (`autosave: false`),
/// `has_one :account`, `:unautosaved_account` (`autosave: false`).
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#[model(table_name = "companies")]
#[has_many(clients_of_firm: Client, foreign_key = client_of, scope = |q| q.filter(Client::type_.eq("Client")).order(Client::id))]
#[has_many(unvalidated_clients_of_firm: Client, foreign_key = client_of, validate = false, scope = |q| q.filter(Client::type_.eq("Client")).order(Client::id))]
#[has_many(clients: Client, foreign_key = firm_id, scope = |q| q.filter(Client::type_.eq("Client")).order(Client::id))]
#[has_many(accounts: Account, foreign_key = firm_id)]
#[has_many(unsavable_clients: UnsavableClient, foreign_key = firm_id)]
#[has_many(unautosaved_accounts: Account, foreign_key = firm_id, autosave = false)]
#[has_one(account: Account, foreign_key = firm_id, validate)]
#[has_one(unautosaved_account: Account, foreign_key = firm_id, autosave = false)]
pub struct Firm {
    pub id: Id<Firm>,
    #[column(name = "type")]
    pub type_: Option<String>,
    #[validate(presence)]
    pub name: Option<String>,
}
crate::ser_model!(Firm);

/// `Client`: `belongs_to :firm` over `client_of`; `name` is required.
#[model(table_name = "companies")]
#[belongs_to(firm: Firm, foreign_key = client_of)]
pub struct Client {
    pub id: Id<Client>,
    #[column(name = "type")]
    pub type_: Option<String>,
    pub firm_id: Option<Id<Firm>>,
    #[validate(presence)]
    pub name: Option<String>,
    pub client_of: Option<Id<Firm>>,
}
crate::ser_model!(Client);

/// `Account`: `credit_limit` is required; `belongs_to :firm` and `:unautosaved_firm`
/// (`autosave: false`).
#[model(table_name = "accounts")]
#[belongs_to(firm: Firm, foreign_key = firm_id)]
#[belongs_to(unautosaved_firm: Firm, foreign_key = firm_id, autosave = false)]
pub struct Account {
    pub id: Id<Account>,
    pub firm_id: Option<Id<Firm>>,
    #[validate(presence)]
    pub credit_limit: Option<i32>,
    pub firm_name: Option<String>,
    pub status: Option<String>,
    #[timestamp(none)]
    pub updated_at: Option<NaiveDateTime>,
}
/// `account.rb`: `scope :open, -> { where("firm_name = ?", "37signals") }` and
/// `scope :available, -> { open }`.
#[scopes]
impl Account {
    #[scope]
    pub fn open(q: Query<Account>) -> Query<Account> {
        q.filter(Account::firm_name.eq("37signals"))
    }
    #[scope]
    pub fn available(q: Query<Account>) -> Query<Account> {
        q.open()
    }
}
impl crate::ser::Ser for Account {
    fn ser(&self) -> serde_json::Value {
        crate::ser::record_wide_null(self)
    }
}

// ---- audit logs, developers ---------------------------------------------------------------------

/// `Developer`: a name is required (`validates_length_of :name, within: 3..20`).
#[model(table_name = "developers")]
pub struct Developer {
    pub id: Id<Developer>,
    #[validate(presence)]
    pub name: Option<String>,
}
crate::ser_model!(Developer);

/// `AuditLog`: `belongs_to :developer, validate: true` and `:unvalidated_developer, validate: false`.
#[model(table_name = "audit_logs")]
#[belongs_to(developer: Developer, foreign_key = developer_id, validate)]
#[belongs_to(unvalidated_developer: Developer, foreign_key = unvalidated_developer_id, validate = false)]
pub struct AuditLog {
    pub id: Id<AuditLog>,
    pub message: String,
    pub developer_id: Id<Developer>,
    pub unvalidated_developer_id: Option<Id<Developer>>,
}
crate::ser_model!(AuditLog);

// ---- orders, customers; mice, squeaks -----------------------------------------------------------

#[model(table_name = "customers")]
pub struct Customer {
    pub id: Id<Customer>,
    pub name: Option<String>,
}
crate::ser_model!(Customer);

/// `Order`: `belongs_to :billing` and `:shipping`, both a `Customer`.
#[model(table_name = "orders")]
#[belongs_to(billing: Customer, foreign_key = billing_customer_id)]
#[belongs_to(shipping: Customer, foreign_key = shipping_customer_id)]
pub struct Order {
    pub id: Id<Order>,
    pub billing_customer_id: Option<Id<Customer>>,
    pub shipping_customer_id: Option<Id<Customer>>,
}
crate::ser_model!(Order);

#[model(table_name = "mice")]
#[has_many(squeaks: Squeak, foreign_key = mouse_id)]
pub struct Mouse {
    pub id: Id<Mouse>,
    #[validate(presence)]
    pub name: Option<String>,
}
crate::ser_model!(Mouse);

#[model(table_name = "squeaks")]
#[belongs_to(mouse: Mouse, foreign_key = mouse_id)]
pub struct Squeak {
    pub id: Id<Squeak>,
    pub mouse_id: Option<Id<Mouse>>,
}
crate::ser_model!(Squeak);

// ---- molecules, electrons -----------------------------------------------------------------------

#[model(table_name = "molecules")]
#[has_many(electrons: Electron, foreign_key = molecule_id, autosave)]
pub struct Molecule {
    pub id: Id<Molecule>,
    pub name: Option<String>,
}
crate::ser_model!(Molecule);

#[model(table_name = "electrons")]
pub struct Electron {
    pub id: Id<Electron>,
    pub molecule_id: Option<Id<Molecule>>,
    #[validate(presence)]
    pub name: Option<String>,
}
crate::ser_model!(Electron);

// ---- pirates, ships, birds, parrots -------------------------------------------------------------

/// `Pirate`: `has_many :birds` (autosave), `has_and_belongs_to_many :parrots` (autosave),
/// `:plain_parrots` (none written) and `:non_validated_parrots` (`validate: false`).
#[model(table_name = "pirates")]
#[has_one(ship: Ship, foreign_key = pirate_id, autosave)]
#[has_one(non_validated_ship: Ship, foreign_key = pirate_id)]
#[belongs_to(parrot: Parrot, foreign_key = parrot_id, validate)]
#[belongs_to(non_validated_parrot: Parrot, foreign_key = non_validated_parrot_id)]
#[has_many(birds: Bird, foreign_key = pirate_id, autosave, scope = |q| q.order(Bird::id))]
#[has_many(treasures: PirateTreasure, as = looter)]
#[has_many(great_treasures: PirateTreasure, as = looter, autosave)]
#[has_and_belongs_to_many(parrots: Parrot, join_table = "parrots_pirates", autosave)]
#[has_and_belongs_to_many(plain_parrots: Parrot, join_table = "parrots_pirates")]
#[has_and_belongs_to_many(non_validated_parrots: Parrot, join_table = "parrots_pirates", validate = false)]
pub struct Pirate {
    pub id: Id<Pirate>,
    #[validate(presence)]
    pub catchphrase: Option<String>,
    pub parrot_id: Option<Id<Parrot>>,
    pub non_validated_parrot_id: Option<Id<Parrot>>,
}
crate::ser_model!(Pirate);

#[model(table_name = "ships")]
#[belongs_to(pirate: Pirate, foreign_key = pirate_id, autosave)]
pub struct Ship {
    pub id: Id<Ship>,
    #[validate(presence)]
    pub name: Option<String>,
    pub pirate_id: Option<Id<Pirate>>,
}
crate::ser_model!(Ship);

/// `Ship` with `validates_format_of :name, with: /\w/` added next to the presence rule.
#[model(table_name = "ships")]
pub struct FormattedShip {
    pub id: Id<FormattedShip>,
    #[validate(presence, format = has_word_character)]
    pub name: Option<String>,
    pub pirate_id: Option<i64>,
}
crate::ser_model!(FormattedShip);

fn has_word_character(name: &str) -> bool {
    name.chars().any(|c| c.is_alphanumeric() || c == '_')
}

#[model(table_name = "birds")]
#[belongs_to(pirate: Pirate, foreign_key = pirate_id)]
pub struct Bird {
    pub id: Id<Bird>,
    #[validate(presence)]
    pub name: Option<String>,
    pub color: Option<String>,
    pub pirate_id: Option<Id<Pirate>>,
}
crate::ser_model!(Bird);

#[model(table_name = "parrots")]
#[has_and_belongs_to_many(pirates: Pirate, join_table = "parrots_pirates")]
pub struct Parrot {
    pub id: Id<Parrot>,
    #[validate(presence)]
    pub name: Option<String>,
    #[column(default)]
    pub updated_count: Option<i32>,
}
crate::ser_model!(Parrot);

// ---- posts, comments; invoices, line items ------------------------------------------------------

/// `Comment`: `belongs_to :post` over a non-nullable key; the `Post` is the whole generated row.
#[model(table_name = "comments")]
#[belongs_to(post: Post, foreign_key = post_id, counter_cache = legacy_comments_count)]
pub struct Comment {
    pub id: Id<Comment>,
    pub post_id: Id<Post>,
    pub body: String,
}
crate::ser_model!(Comment);

/// `PostWithAfterCreateCallback`: `has_many :comments` and `has_and_belongs_to_many :categories`.
#[model(table_name = "posts")]
#[has_many(comments: PostComment, foreign_key = post_id)]
#[has_and_belongs_to_many(categories: Category, join_table = "categories_posts", foreign_key = "post_id", association_foreign_key = "category_id")]
pub struct CategorizedPost {
    pub id: Id<CategorizedPost>,
    pub title: String,
    pub body: String,
}
crate::ser_model!(CategorizedPost);

#[model(table_name = "comments")]
pub struct PostComment {
    pub id: Id<PostComment>,
    pub post_id: Id<CategorizedPost>,
    pub body: String,
}
crate::ser_model!(PostComment);

#[model(table_name = "categories")]
pub struct Category {
    pub id: Id<Category>,
    pub name: Option<String>,
}
crate::ser_model!(Category);

/// `Invoice`: `has_many :line_items, autosave: true`.
#[model(table_name = "invoices")]
#[has_many(line_items: LineItem, foreign_key = invoice_id, autosave)]
pub struct Invoice {
    pub id: Id<Invoice>,
    #[column(default)]
    pub balance: Option<i32>,
}
crate::ser_model!(Invoice);

/// `LineItem`: `belongs_to :invoice, touch: true`.
#[model(table_name = "line_items")]
#[belongs_to(invoice: Invoice, foreign_key = invoice_id, touch)]
pub struct LineItem {
    pub id: Id<LineItem>,
    pub invoice_id: Option<Id<Invoice>>,
    pub amount: Option<i32>,
}
crate::ser_model!(LineItem);

// ---- nested attributes through three levels (nested_attributes_test.rb) -------------------------

/// `Pirate`: `has_one :ship` and `accepts_nested_attributes_for :ship, allow_destroy: true`.
#[model(table_name = "pirates", params)]
#[has_one(ship: NestedShip, foreign_key = pirate_id, nested(allow_destroy))]
pub struct NestedPirate {
    pub id: Id<NestedPirate>,
    #[validate(presence)]
    pub catchphrase: Option<String>,
}
crate::ser_model!(NestedPirate);

/// `Ship`: `has_many :parts` with `accepts_nested_attributes_for :parts, allow_destroy: true`.
#[model(table_name = "ships", params)]
#[has_many(parts: NestedPart, foreign_key = ship_id, nested(allow_destroy))]
pub struct NestedShip {
    pub id: Id<NestedShip>,
    #[validate(presence)]
    pub name: Option<String>,
    pub pirate_id: Option<Id<NestedPirate>>,
}
crate::ser_model!(NestedShip);

/// `ShipPart`: `has_many :trinkets, as: :looter` with `accepts_nested_attributes_for :trinkets,
/// allow_destroy: true`.
#[model(table_name = "ship_parts", params)]
#[has_many(trinkets: NestedTrinket, as = looter, nested(allow_destroy))]
#[belongs_to(ship: NestedShip, foreign_key = ship_id, nested)]
pub struct NestedPart {
    pub id: Id<NestedPart>,
    #[validate(presence)]
    pub name: Option<String>,
    pub ship_id: Option<Id<NestedShip>>,
}
crate::ser_model!(NestedPart);

/// `Treasure` as a `ShipPart` trinket: `belongs_to :looter, polymorphic: true`.
#[model(table_name = "treasures", params)]
pub struct NestedTrinket {
    pub id: Id<NestedTrinket>,
    #[validate(presence)]
    pub name: Option<String>,
    #[polymorphic(NestedPart)]
    pub looter: NestedTrinketLooter,
}
crate::ser_model!(NestedTrinket);

// ---- tags, taggings; authors, books ---------------------------------------------------------------

/// `Tag`: `has_one :tagging`.
#[model(table_name = "tags")]
#[has_one(tagging: Tagging, foreign_key = tag_id)]
pub struct Tag {
    pub id: Id<Tag>,
    pub name: Option<String>,
}
crate::ser_model!(Tag);

/// `Tagging`: `belongs_to :taggable, polymorphic: true`, closed over `Post`.
#[model(table_name = "taggings")]
pub struct Tagging {
    pub id: Id<Tagging>,
    pub tag_id: Option<Id<Tag>>,
    #[polymorphic(Post)]
    pub taggable: TaggingTaggable,
}
crate::ser_model!(Tagging);

/// `Author`: `has_many :published_books`.
#[model(table_name = "authors")]
#[has_many(published_books: PublishedBook, foreign_key = author_id)]
pub struct Author {
    pub id: Id<Author>,
    pub name: String,
}
crate::ser_model!(Author);

/// `PublishedBook`: `validates_uniqueness_of :isbn`.
#[model(table_name = "books")]
pub struct PublishedBook {
    pub id: Id<PublishedBook>,
    pub author_id: Option<Id<Author>>,
    pub name: Option<String>,
    #[validate(uniqueness)]
    pub isbn: Option<String>,
}
crate::ser_model!(PublishedBook);

// ---- eyes, irises; treasures; replies; unsavable clients; owners and pets ---------------------------

/// `Eye`: `has_one :iris_with_read_only_foreign_key` with `accepts_nested_attributes_for`.
#[model(table_name = "eyes", params)]
#[has_one(iris: Iris, foreign_key = eye_id, nested)]
pub struct Eye {
    pub id: Id<Eye>,
}
crate::ser_model!(Eye);

/// `IrisWithReadOnlyForeignKey`: `attr_readonly :eye_id`.
#[model(table_name = "iris", params)]
pub struct Iris {
    pub id: Id<Iris>,
    #[column(readonly)]
    pub eye_id: Option<Id<Eye>>,
    pub color: Option<String>,
}
crate::ser_model!(Iris);

/// What `validates_numericality_of :price` rejects, as a stored sentinel: a column of numbers cannot
/// hold `"not a number"` (the typed rule is a gap, `numericality-rule`), so a negative price
/// stands for it and carries Rails' message.
#[allow(
    clippy::trivially_copy_pass_by_ref,
    reason = "pub signature is frozen; the tests pass a reference"
)]
fn is_a_number(price: &i32) -> std::result::Result<(), String> {
    if *price < 0 {
        Err("is not a number".to_owned())
    } else {
        Ok(())
    }
}

/// `Treasure` looted by a pirate: `has_many :price_estimates, as: :estimate_of` (autosave).
#[model(table_name = "treasures")]
#[has_many(price_estimates: PriceEstimate, as = estimate_of, autosave)]
pub struct PirateTreasure {
    pub id: Id<PirateTreasure>,
    pub name: Option<String>,
    #[polymorphic(Pirate)]
    pub looter: PirateTreasureLooter,
}
crate::ser_model!(PirateTreasure);

#[model(table_name = "price_estimates")]
pub struct PriceEstimate {
    pub id: Id<PriceEstimate>,
    #[polymorphic(PirateTreasure)]
    pub estimate_of: PriceEstimateOf,
    #[validate(custom = is_a_number)]
    pub price: Option<i32>,
}
crate::ser_model!(PriceEstimate);

/// `Reply` (a topic): `has_many :silly_unique_replies`.
#[model(table_name = "topics")]
#[has_many(silly_unique_replies: SillyUniqueReply, foreign_key = parent_id)]
pub struct Reply {
    pub id: Id<Reply>,
    #[column(name = "type")]
    pub type_: Option<String>,
}
crate::ser_model!(Reply);

/// `SillyUniqueReply`: `validates :content, uniqueness: true`.
#[model(table_name = "topics")]
pub struct SillyUniqueReply {
    pub id: Id<SillyUniqueReply>,
    #[column(name = "type")]
    pub type_: Option<String>,
    #[validate(uniqueness)]
    pub content: Option<String>,
    pub parent_id: Option<Id<Reply>>,
}
crate::ser_model!(SillyUniqueReply);

/// Rails' `client.throw_on_save = true` is instance state; a chain callback is a function of the
/// write, so the flag is this value in the client's `description`.
pub const THROW_ON_SAVE: &str = "throw_on_save";

/// `Client` with `before_save { throw :abort if throw_on_save }`.
#[model(table_name = "companies", callbacks)]
pub struct UnsavableClient {
    pub id: Id<UnsavableClient>,
    #[column(name = "type")]
    pub type_: Option<String>,
    pub firm_id: Option<Id<Firm>>,
    #[validate(presence)]
    pub name: Option<String>,
    #[column(default)]
    pub description: Option<String>,
}
crate::ser_model!(UnsavableClient);

impl Callbacks for UnsavableClient {
    fn callbacks(chain: &mut Chain<Self>) {
        chain.before_save(|draft| {
            if draft.get(Self::description).as_deref() == Some(THROW_ON_SAVE) {
                return Err(Error::aborted::<Self>(Op::Create));
            }
            Ok(())
        });
    }
}

/// `Owner`, keyed on `owner_id`: `accepts_nested_attributes_for :pets, allow_destroy: true`.
#[model(table_name = "owners")]
#[has_many(pets: OwnedPet, foreign_key = owner_id, nested(allow_destroy))]
pub struct PetOwner {
    #[primary_key]
    pub owner_id: Id<PetOwner>,
    pub name: Option<String>,
}
crate::ser_model!(PetOwner);

/// `Pet`, keyed on `pet_id`.
#[model(table_name = "pets", params)]
pub struct OwnedPet {
    #[primary_key]
    pub pet_id: Id<OwnedPet>,
    pub name: Option<String>,
    pub owner_id: Option<Id<PetOwner>>,
    #[timestamp(created)]
    pub created_at: NaiveDateTime,
    #[timestamp(updated)]
    pub updated_at: NaiveDateTime,
}
crate::ser_model!(OwnedPet);
