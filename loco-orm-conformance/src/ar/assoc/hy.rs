//! Unit HY (D242): models for the rows ported by the hygiene pass.

use loco_orm::prelude::*;

use crate::ar::assoc::Comment;
use crate::ar::rq::RqAuthor;

/// `Book` (`book.rb`) with `belongs_to :author` and every column of its table; the integer-enum
/// columns are plain integers here (the record serialiser names them by table and column).
#[model(table_name = "books")]
#[belongs_to(author: RqAuthor, foreign_key = author_id)]
pub struct HyBook {
    pub id: Id<HyBook, i32>,
    pub author_id: Option<Id<RqAuthor>>,
    pub format: Option<String>,
    pub format_record_id: Option<i32>,
    pub format_record_type: Option<String>,
    pub name: Option<String>,
    #[column(default)]
    pub status: Option<i32>,
    #[column(default)]
    pub last_read: Option<i32>,
    pub nullable_status: Option<i32>,
    #[column(default)]
    pub language: Option<i32>,
    #[column(default)]
    pub author_visibility: Option<i32>,
    #[column(default)]
    pub illustrator_visibility: Option<i32>,
    #[column(default)]
    pub font_size: Option<i32>,
    #[column(default)]
    pub difficulty: Option<i32>,
    pub rating: Option<f64>,
    #[column(default)]
    pub cover: Option<String>,
    #[column(default)]
    pub symbol_status: Option<String>,
    pub isbn: Option<String>,
    pub external_id: Option<String>,
    pub original_name: Option<String>,
    pub published_on: Option<NaiveDateTime>,
    pub boolean_status: Option<bool>,
    #[column(default)]
    pub tags_count: Option<i32>,
    #[timestamp(created)]
    pub created_at: Option<NaiveDateTime>,
    #[timestamp(updated)]
    pub updated_at: Option<NaiveDateTime>,
    #[timestamp(updated)]
    pub updated_on: Option<Date>,
}
crate::ser_model!(HyBook);

// ---- `relation/select_test.rb`: the shapes a select list names its entries by -------------------

/// `title` and `post_title`: `select("UPPER(title)" => :title, title: :post_title)`.
#[model(table_name = "posts")]
pub struct HySel {
    pub id: Id<HySel>,
    pub title: String,
    pub post_title: String,
}
crate::ser_model!(HySel);

/// `select("UPPER(title)" => :from, title: :group)`: both names are reserved words.
#[model(table_name = "posts")]
pub struct HyReserved {
    pub id: Id<HyReserved>,
    #[column(name = "from")]
    pub from_: String,
    #[column(name = "group")]
    pub group_: String,
}
crate::ser_model!(HyReserved);

/// `posts: { title: :post_title }, comments: { body: :comment_body }`.
#[model(table_name = "posts")]
pub struct HyFew {
    pub id: Id<HyFew>,
    pub post_title: String,
    pub comment_body: String,
}
crate::ser_model!(HyFew);

/// The two comment bodies of `comments` and `comments_with_extend`.
#[model(table_name = "posts")]
pub struct HyTwo {
    pub id: Id<HyTwo>,
    pub post_title: String,
    pub comment_body: String,
    pub comment_body_2: String,
}
crate::ser_model!(HyTwo);

loco_orm::alias!(
    /// The second read of `comments` in `Post.joins(:comments, :comments_with_extend)`.
    pub CommentsWithExtend = Comment as "comments_with_extend_posts"
);

// ---- `associations/eager_singularization_test.rb`: tables the test makes itself ---------------

/// `EagerSingularizationTest::Virus`: `belongs_to :octopus` (table `viri`).
#[model(table_name = "viri")]
#[belongs_to(octopus: Octopus, foreign_key = octopus_id)]
pub struct Virus {
    pub id: Id<Virus>,
    pub octopus_id: Option<Id<Octopus>>,
    pub species: Option<String>,
}
crate::ser_model!(Virus);

/// `Octopus`: `has_one :virus` (table `octopi`).
#[model(table_name = "octopi")]
#[has_one(virus: Virus, foreign_key = octopus_id)]
pub struct Octopus {
    pub id: Id<Octopus>,
    pub species: Option<String>,
}
crate::ser_model!(Octopus);

/// `Pass`: `belongs_to :bus`.
#[model(table_name = "passes")]
#[belongs_to(bus: Bus, foreign_key = bus_id)]
pub struct Pass {
    pub id: Id<Pass>,
    pub bus_id: Option<Id<Bus>>,
    pub rides: Option<i32>,
}
crate::ser_model!(Pass);

/// `Bus`: `has_many :passes` (table `buses`).
#[model(table_name = "buses")]
#[has_many(passes: Pass, foreign_key = bus_id)]
pub struct Bus {
    pub id: Id<Bus>,
    pub name: Option<String>,
}
crate::ser_model!(Bus);

/// `Crisis` of this test: `has_many :analyses`, `:successes, through:`, `:dresses`,
/// `:compresses, through:` (the habtm side is `hc::Crisis`).
#[model(table_name = "crises")]
#[has_many(analyses: Analysis, foreign_key = crisis_id)]
#[has_many(successes: Success, through = analyses, source = success)]
#[has_many(dresses: Dress, foreign_key = crisis_id)]
#[has_many(compresses: Compress, through = dresses, source = compresses)]
pub struct SingCrisis {
    pub id: Id<SingCrisis>,
    pub name: Option<String>,
}
crate::ser_model!(SingCrisis);

/// `Analysis`: `belongs_to :crisis`, `belongs_to :success`.
#[model(table_name = "analyses")]
#[belongs_to(crisis: SingCrisis, foreign_key = crisis_id)]
#[belongs_to(success: Success, foreign_key = success_id)]
pub struct Analysis {
    pub id: Id<Analysis>,
    pub crisis_id: Option<Id<SingCrisis>>,
    pub success_id: Option<Id<Success>>,
}
crate::ser_model!(Analysis);

/// `Success`: `has_many :analyses`, `has_many :crises, through: :analyses`.
#[model(table_name = "successes")]
#[has_many(analyses: Analysis, foreign_key = success_id)]
#[has_many(crises: SingCrisis, through = analyses, source = crisis)]
pub struct Success {
    pub id: Id<Success>,
    pub name: Option<String>,
}
crate::ser_model!(Success);

/// `Dress`: `belongs_to :crisis`, `has_many :compresses`.
#[model(table_name = "dresses")]
#[belongs_to(crisis: SingCrisis, foreign_key = crisis_id)]
#[has_many(compresses: Compress, foreign_key = dress_id)]
pub struct Dress {
    pub id: Id<Dress>,
    pub crisis_id: Option<Id<SingCrisis>>,
}
crate::ser_model!(Dress);

/// `Compress`: `belongs_to :dress`.
#[model(table_name = "compresses")]
#[belongs_to(dress: Dress, foreign_key = dress_id)]
pub struct Compress {
    pub id: Id<Compress>,
    pub dress_id: Option<Id<Dress>>,
}
crate::ser_model!(Compress);

// ---- `associations/bidirectional_destroy_dependencies_test.rb` --------------------------------

use std::sync::Mutex;

/// `Content.destroyed_ids`.
pub static CONTENT_DESTROYED: Mutex<Vec<i64>> = Mutex::new(Vec::new());
/// `ContentPosition.destroyed_ids`.
pub static POSITION_DESTROYED: Mutex<Vec<i64>> = Mutex::new(Vec::new());

/// `Content`: `has_one :content_position, dependent: :destroy`; `before_destroy` records the id.
#[model(table_name = "content", callbacks)]
#[has_one(content_position: HyContentPosition, foreign_key = content_id, dependent = delete)]
pub struct HyContent {
    pub id: Id<HyContent>,
    pub title: Option<String>,
    pub book_id: Option<i64>,
    pub book_destroy_async_id: Option<i64>,
}
crate::ser_model!(HyContent);

impl Callbacks for HyContent {
    fn callbacks(chain: &mut Chain<Self>) {
        chain.before_destroy(|content| {
            CONTENT_DESTROYED
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .push(*content.id.get());
            Ok(())
        });
    }
}

/// How often [`HyContentTwice`] was asked to be destroyed (`@destroy_count`).
pub static DESTROY_COUNT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// `ContentWhichRequiresTwoDestroyCalls`: its `before_destroy` throws `:abort` the first time.
#[model(table_name = "content", callbacks)]
#[has_one(content_position: HyContentPosition, foreign_key = content_id, dependent = delete)]
pub struct HyContentTwice {
    pub id: Id<HyContentTwice>,
    pub title: Option<String>,
}

impl Callbacks for HyContentTwice {
    fn callbacks(chain: &mut Chain<Self>) {
        chain.before_destroy(|_| {
            if DESTROY_COUNT.fetch_add(1, std::sync::atomic::Ordering::SeqCst) == 0 {
                return Err(Error::aborted::<Self>(loco_orm::model::Op::Delete));
            }
            Ok(())
        });
    }
}

/// `ContentPosition`: `belongs_to :content, dependent: :destroy`.
#[model(table_name = "content_positions", callbacks)]
#[belongs_to(content: HyContent, foreign_key = content_id, dependent = delete)]
pub struct HyContentPosition {
    pub id: Id<HyContentPosition>,
    pub content_id: Option<Id<HyContent>>,
}
crate::ser_model!(HyContentPosition);

impl Callbacks for HyContentPosition {
    fn callbacks(chain: &mut Chain<Self>) {
        chain.before_destroy(|position| {
            POSITION_DESTROYED
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .push(*position.id.get());
            Ok(())
        });
    }
}

// ---- `associations/required_test.rb`: tables the test makes itself ----------------------------

/// `RequiredAssociationsTest::Parent`: `has_one :child`, not required.
#[model(table_name = "parents")]
#[has_one(child: ReqChild, foreign_key = parent_id)]
pub struct ReqParent {
    pub id: Id<ReqParent>,
}
crate::ser_model!(ReqParent);

/// `Child`: `belongs_to :parent` with `belongs_to_required_by_default = false`: the column is
/// nullable and the field an `Option`.
#[model(table_name = "children")]
#[belongs_to(parent: ReqParent, foreign_key = parent_id)]
pub struct ReqChild {
    pub id: Id<ReqChild>,
    pub parent_id: Option<Id<ReqParent>>,
}
crate::ser_model!(ReqChild);

/// `subclass_of(Parent) { has_one :child, required: true, inverse_of: false }`.
#[model(table_name = "parents")]
#[has_one(child: ReqOneChild, foreign_key = parent_id, required)]
pub struct ReqOneParent {
    pub id: Id<ReqOneParent>,
}
crate::ser_model!(ReqOneParent);

/// Its child: `children (parent_id)`.
#[model(table_name = "children")]
pub struct ReqOneChild {
    pub id: Id<ReqOneChild>,
    pub parent_id: Option<Id<ReqOneParent>>,
}
crate::ser_model!(ReqOneChild);

/// `subclass_of(Child) { belongs_to :parent, required: true, inverse_of: false }`. The key can be
/// NULL in the table, so the model asks for the parent (`Id`, not `Option<Id>`, would ask the compiler).
#[model(table_name = "children")]
#[belongs_to(parent: ReqParent, foreign_key = parent_id, required)]
pub struct ReqMustChild {
    pub id: Id<ReqMustChild>,
    pub parent_id: Option<Id<ReqParent>>,
}
crate::ser_model!(ReqMustChild);

// ---- `touch_later_test.rb`: `Node` and `Tree` with their touching `belongs_to` ------------------

/// `Tree` (`tree.rb`): `updated_at` is stamped by a touch.
#[model(table_name = "trees")]
pub struct HyTree {
    pub id: Id<HyTree>,
    pub name: Option<String>,
    #[timestamp(updated)]
    pub updated_at: Option<NaiveDateTime>,
}
crate::ser_model!(HyTree);

/// `Node` (`node.rb`): `belongs_to :tree, touch: true`, `belongs_to :parent, class_name: "Node",
/// touch: true, optional: true`.
#[model(table_name = "nodes")]
#[belongs_to(tree: HyTree, foreign_key = tree_id, touch)]
#[belongs_to(parent: HyNode, foreign_key = parent_id, touch)]
pub struct HyNode {
    pub id: Id<HyNode>,
    pub tree_id: Option<Id<HyTree>>,
    pub parent_id: Option<Id<HyNode>>,
    pub name: Option<String>,
    #[timestamp(updated)]
    pub updated_at: Option<NaiveDateTime>,
}
crate::ser_model!(HyNode);

// ---- `reflection_test.rb`: the option rules of a reflection ------------------------------------

/// Models named as Rails names them, so a described relation reads `active_record: "Pirate"`.
pub mod refl {
    use loco_orm::prelude::*;

    use crate::ar::assoc::a2::{Bird, Parrot, Ship};
    use crate::ar::assoc::e4::Matey;
    use crate::schema::b::Bulb;

    /// `Pirate` (`pirate.rb`): all 19 of its relations, in the file's order. The autosave ones are
    /// those `accepts_nested_attributes_for` makes; the rest carry no option.
    #[model(table_name = "pirates")]
    #[belongs_to(parrot: Parrot, foreign_key = parrot_id, validate)]
    #[belongs_to(non_validated_parrot: Parrot, foreign_key = parrot_id)]
    #[has_and_belongs_to_many(parrots: Parrot, join_table = "parrots_pirates", autosave, validate)]
    #[has_and_belongs_to_many(non_validated_parrots: Parrot, join_table = "parrots_pirates")]
    #[has_and_belongs_to_many(parrots_with_method_callbacks: Parrot, join_table = "parrots_pirates", autosave)]
    #[has_and_belongs_to_many(parrots_with_proc_callbacks: Parrot, join_table = "parrots_pirates", autosave)]
    #[has_and_belongs_to_many(autosaved_parrots: Parrot, join_table = "parrots_pirates", autosave)]
    #[has_many(treasures: Treasure, as = looter)]
    #[has_many(treasure_estimates: PriceEstimate, through = treasures, source = price_estimates)]
    #[has_one(ship: Ship, foreign_key = pirate_id, autosave)]
    #[has_one(update_only_ship: Ship, foreign_key = pirate_id, autosave)]
    #[has_one(non_validated_ship: Ship, foreign_key = pirate_id)]
    #[has_many(birds: Bird, foreign_key = pirate_id, autosave)]
    #[has_many(birds_with_method_callbacks: Bird, foreign_key = pirate_id, autosave)]
    #[has_many(birds_with_proc_callbacks: Bird, foreign_key = pirate_id, autosave)]
    #[has_many(birds_with_reject_all_blank: Bird, foreign_key = pirate_id, autosave)]
    #[has_one(foo_bulb: Bulb, foreign_key = car_id, scope = |q| q.filter(Bulb::name.eq("foo")))]
    #[has_many(mateys: Matey, foreign_key = pirate_id)]
    #[has_one(attacker_matey: Matey, foreign_key = target_id)]
    pub struct Pirate {
        pub id: Id<Pirate>,
        pub parrot_id: Option<Id<Parrot>>,
    }
    crate::ser_model!(Pirate);

    /// `Treasure`: `belongs_to :looter, polymorphic: true`, `has_many :price_estimates, as: :estimate_of`.
    #[model(table_name = "treasures")]
    #[has_many(price_estimates: PriceEstimate, as = estimate_of)]
    pub struct Treasure {
        pub id: Id<Treasure>,
        pub name: Option<String>,
        #[column(name = "type")]
        pub type_: Option<String>,
        #[polymorphic(Pirate)]
        pub looter: Looter,
        pub ship_id: Option<i64>,
    }
    crate::ser_model!(Treasure);

    /// `PriceEstimate`: `belongs_to :estimate_of, polymorphic: true`.
    #[model(table_name = "price_estimates")]
    pub struct PriceEstimate {
        pub id: Id<PriceEstimate>,
        #[polymorphic(Treasure)]
        pub estimate_of: EstimateOf,
        pub price: Option<i32>,
        pub currency: Option<String>,
    }
    crate::ser_model!(PriceEstimate);

    /// `Client`: the target of `Firm`'s relations (table `companies`).
    #[model(table_name = "companies")]
    pub struct Client {
        pub id: Id<Client>,
        pub firm_id: Option<Id<Firm>>,
    }
    crate::ser_model!(Client);

    /// `Firm`: one relation of each kind per option set `ActiveRecord::Reflection.create(kind,
    /// name, nil, options, Firm)` is given: none, `validate: true`, `autosave: true`, and
    /// `autosave: true, validate: false`.
    #[allow(
        clippy::too_long_first_doc_paragraph,
        reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
    )]
    #[model(table_name = "companies")]
    #[has_many(clients: Client, foreign_key = firm_id)]
    #[has_many(clients_validate: Client, foreign_key = firm_id, validate)]
    #[has_many(clients_autosave: Client, foreign_key = firm_id, autosave)]
    #[has_many(clients_never: Client, foreign_key = firm_id, autosave, validate = false)]
    #[has_one(client: Client, foreign_key = firm_id)]
    #[has_one(client_validate: Client, foreign_key = firm_id, validate)]
    #[has_one(client_autosave: Client, foreign_key = firm_id, autosave)]
    #[has_one(client_never: Client, foreign_key = firm_id, autosave, validate = false)]
    #[belongs_to(owner: Client, foreign_key = client_of)]
    #[belongs_to(owner_validate: Client, foreign_key = client_of, validate)]
    #[belongs_to(owner_autosave: Client, foreign_key = client_of, autosave)]
    #[belongs_to(owner_never: Client, foreign_key = client_of, autosave, validate = false)]
    pub struct Firm {
        pub id: Id<Firm>,
        pub client_of: Option<Id<Client>>,
    }
    crate::ser_model!(Firm);
}

// ---- `belongs_to_associations_test.rb`: a required parent (D260) --------------------------------

use crate::ar::cr::{CrAuthor, CrOrder};

/// `Cpk::BookWithRequiredOrder`: `belongs_to :order, foreign_key: [:shop_id, :order_id], required`.
#[model(table_name = "cpk_books", primary_key = (author_id, id))]
#[belongs_to(order: CrOrder, foreign_key = (shop_id, order_id), required)]
pub struct BookWithRequiredOrder {
    pub author_id: Id<CrAuthor>,
    pub id: i32,
    pub title: Option<String>,
    pub order_id: Option<i64>,
    pub shop_id: Option<i32>,
}
crate::ser_model!(BookWithRequiredOrder);

/// `Developer` as the required-parent tests read it: the columns Rails selects.
#[model(table_name = "developers")]
pub struct RqDeveloper {
    pub id: Id<RqDeveloper>,
    pub name: Option<String>,
    #[column(default)]
    pub salary: Option<i32>,
    pub firm_id: Option<i64>,
    pub mentor_id: Option<i32>,
    pub legacy_created_at: Option<NaiveDateTime>,
    pub legacy_updated_at: Option<NaiveDateTime>,
    pub legacy_created_on: Option<NaiveDateTime>,
    pub legacy_updated_on: Option<NaiveDateTime>,
}
crate::ser_model!(RqDeveloper);

/// `ShipRequired`: `self.table_name = "ships"`, `belongs_to :developer, required: true`.
#[model(table_name = "ships")]
#[belongs_to(developer: RqDeveloper, foreign_key = developer_id, required)]
pub struct RqShip {
    pub id: Id<RqShip>,
    pub name: Option<String>,
    pub developer_id: Option<Id<RqDeveloper>>,
    #[timestamp(created)]
    pub created_at: Option<NaiveDateTime>,
    #[timestamp(created)]
    pub created_on: Option<NaiveDateTime>,
    #[timestamp(updated)]
    pub updated_at: Option<NaiveDateTime>,
    #[timestamp(updated)]
    pub updated_on: Option<NaiveDateTime>,
}
crate::ser_model!(RqShip);

/// The `Temp` model of the test: the same with `belongs_to_required_validates_foreign_key = true`.
#[model(table_name = "ships")]
#[belongs_to(developer: RqDeveloper, foreign_key = developer_id, required = always)]
pub struct RqShipAlways {
    pub id: Id<RqShipAlways>,
    pub name: Option<String>,
    pub developer_id: Option<Id<RqDeveloper>>,
    #[timestamp(created)]
    pub created_at: Option<NaiveDateTime>,
    #[timestamp(created)]
    pub created_on: Option<NaiveDateTime>,
    #[timestamp(updated)]
    pub updated_at: Option<NaiveDateTime>,
    #[timestamp(updated)]
    pub updated_on: Option<NaiveDateTime>,
}
crate::ser_model!(RqShipAlways);

// ---- `eager_load_nested_include_test.rb`: `Author.includes(posts: :comments, categorizations:
// :category, author_favorites: :favorite_author)` (D242, `assoc-fixture-models`) ---------------

/// `Author` with every column of `authors` and the three includes of the test.
#[model(table_name = "authors")]
#[has_many(posts: NiPost, foreign_key = author_id)]
#[has_many(categorizations: NiCategorization, foreign_key = author_id)]
#[has_many(author_favorites: NiAuthorFavorite, foreign_key = author_id)]
pub struct NiAuthor {
    pub id: Id<NiAuthor>,
    pub name: String,
    pub author_address_id: Option<i32>,
    pub author_address_extra_id: Option<i32>,
    pub organization_id: Option<String>,
    pub owned_essay_id: Option<String>,
    pub published_author_id: Option<i32>,
}
crate::ser_model!(NiAuthor);

/// `Post`: `has_many :comments`.
#[model(table_name = "posts")]
#[has_many(comments: NiComment, foreign_key = post_id)]
pub struct NiPost {
    pub id: Id<NiPost>,
    pub author_id: Option<Id<NiAuthor>>,
    pub title: String,
    pub body: String,
}
crate::ser_model!(NiPost);

/// `Comment`: `belongs_to :post`.
#[model(table_name = "comments")]
pub struct NiComment {
    pub id: Id<NiComment>,
    pub post_id: Id<NiPost>,
    pub body: String,
}
crate::ser_model!(NiComment);

/// `Categorization`: `belongs_to :category`, `belongs_to :author`.
#[model(table_name = "categorizations")]
#[belongs_to(category: NiCategory, foreign_key = category_id)]
pub struct NiCategorization {
    pub id: Id<NiCategorization>,
    pub category_id: Option<Id<NiCategory>>,
    pub post_id: Option<Id<NiPost>>,
    pub author_id: Option<Id<NiAuthor>>,
}
crate::ser_model!(NiCategorization);

/// `Category`.
#[model(table_name = "categories")]
pub struct NiCategory {
    pub id: Id<NiCategory>,
    pub name: String,
}
crate::ser_model!(NiCategory);

/// `AuthorFavorite`: `belongs_to :favorite_author, class_name: "Author"`.
#[model(table_name = "author_favorites")]
#[belongs_to(favorite_author: NiAuthor, foreign_key = favorite_author_id)]
pub struct NiAuthorFavorite {
    pub id: Id<NiAuthorFavorite>,
    pub author_id: Option<Id<NiAuthor>>,
    pub favorite_author_id: Option<Id<NiAuthor>>,
}
crate::ser_model!(NiAuthorFavorite);

// ---- cars with a bulb that cannot be destroyed (replace failure) -------------------------------

/// `Car`: `has_many :failed_bulbs, class_name: "FailedBulb", dependent: :destroy` (`car.rb`).
#[model(table_name = "cars")]
#[has_many(failed_bulbs: HyFailedBulb, foreign_key = car_id, dependent = delete)]
pub struct HyFailedCar {
    pub id: Id<HyFailedCar>,
    pub name: Option<String>,
    pub engines_count: Option<i32>,
    pub bulbs_count: Option<i32>,
    #[column(default)]
    pub wheels_count: i32,
    #[column(default)]
    pub lock_version: i32,
    #[timestamp(created)]
    pub created_at: NaiveDateTime,
    #[timestamp(updated)]
    pub updated_at: NaiveDateTime,
}
crate::ser_model!(HyFailedCar);

fn hy_defaulty(q: Query<HyFailedBulb>) -> Query<HyFailedBulb> {
    q.filter(HyFailedBulb::name.eq("defaulty"))
}

/// `FailedBulb < Bulb`: `before_destroy { throw(:abort) }`, over `Bulb`'s default scope.
#[model(table_name = "bulbs", default_scope = hy_defaulty, callbacks)]
#[belongs_to(car: HyFailedCar, foreign_key = car_id)]
pub struct HyFailedBulb {
    #[column(name = "ID")]
    pub id: Id<HyFailedBulb>,
    pub car_id: Option<Id<HyFailedCar>>,
    pub name: Option<String>,
    #[column(default)]
    pub frickinawesome: Option<bool>,
    pub color: Option<String>,
}
crate::ser_model!(HyFailedBulb);

impl Callbacks for HyFailedBulb {
    fn before_destroy(&self) -> Result<()> {
        Err(Error::aborted::<Self>(Op::Delete))
    }
}
