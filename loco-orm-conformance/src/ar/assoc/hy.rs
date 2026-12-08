//! Unit HY (D242): models for the rows ported by the hygiene pass.

use loco_orm::prelude::*;
use loco_orm::Model;

use crate::ar::assoc::Comment;
use crate::ar::rq::RqAuthor;

/// `Book` (`book.rb`) with `belongs_to :author` and every column of its table; the integer-enum
/// columns are plain integers here (the record serialiser names them by table and column).
#[model(table = "books")]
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
#[model(table = "posts")]
pub struct HySel {
    pub id: Id<HySel>,
    pub title: String,
    pub post_title: String,
}
crate::ser_model!(HySel);

/// `select("UPPER(title)" => :from, title: :group)`: both names are reserved words.
#[model(table = "posts")]
pub struct HyReserved {
    pub id: Id<HyReserved>,
    #[column(name = "from")]
    pub from_: String,
    #[column(name = "group")]
    pub group_: String,
}
crate::ser_model!(HyReserved);

/// `posts: { title: :post_title }, comments: { body: :comment_body }`.
#[model(table = "posts")]
pub struct HyFew {
    pub id: Id<HyFew>,
    pub post_title: String,
    pub comment_body: String,
}
crate::ser_model!(HyFew);

/// The two comment bodies of `comments` and `comments_with_extend`.
#[model(table = "posts")]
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
#[model(table = "viri")]
#[belongs_to(octopus: Octopus, foreign_key = octopus_id)]
pub struct Virus {
    pub id: Id<Virus>,
    pub octopus_id: Option<Id<Octopus>>,
    pub species: Option<String>,
}
crate::ser_model!(Virus);

/// `Octopus`: `has_one :virus` (table `octopi`).
#[model(table = "octopi")]
#[has_one(virus: Virus, foreign_key = octopus_id)]
pub struct Octopus {
    pub id: Id<Octopus>,
    pub species: Option<String>,
}
crate::ser_model!(Octopus);

/// `Pass`: `belongs_to :bus`.
#[model(table = "passes")]
#[belongs_to(bus: Bus, foreign_key = bus_id)]
pub struct Pass {
    pub id: Id<Pass>,
    pub bus_id: Option<Id<Bus>>,
    pub rides: Option<i32>,
}
crate::ser_model!(Pass);

/// `Bus`: `has_many :passes` (table `buses`).
#[model(table = "buses")]
#[has_many(passes: Pass, foreign_key = bus_id)]
pub struct Bus {
    pub id: Id<Bus>,
    pub name: Option<String>,
}
crate::ser_model!(Bus);

/// `Crisis` of this test: `has_many :analyses`, `:successes, through:`, `:dresses`,
/// `:compresses, through:` (the habtm side is `hc::Crisis`).
#[model(table = "crises")]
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
#[model(table = "analyses")]
#[belongs_to(crisis: SingCrisis, foreign_key = crisis_id)]
#[belongs_to(success: Success, foreign_key = success_id)]
pub struct Analysis {
    pub id: Id<Analysis>,
    pub crisis_id: Option<Id<SingCrisis>>,
    pub success_id: Option<Id<Success>>,
}
crate::ser_model!(Analysis);

/// `Success`: `has_many :analyses`, `has_many :crises, through: :analyses`.
#[model(table = "successes")]
#[has_many(analyses: Analysis, foreign_key = success_id)]
#[has_many(crises: SingCrisis, through = analyses, source = crisis)]
pub struct Success {
    pub id: Id<Success>,
    pub name: Option<String>,
}
crate::ser_model!(Success);

/// `Dress`: `belongs_to :crisis`, `has_many :compresses`.
#[model(table = "dresses")]
#[belongs_to(crisis: SingCrisis, foreign_key = crisis_id)]
#[has_many(compresses: Compress, foreign_key = dress_id)]
pub struct Dress {
    pub id: Id<Dress>,
    pub crisis_id: Option<Id<SingCrisis>>,
}
crate::ser_model!(Dress);

/// `Compress`: `belongs_to :dress`.
#[model(table = "compresses")]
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
#[model(table = "content", callbacks)]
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

/// `ContentPosition`: `belongs_to :content, dependent: :destroy`.
#[model(table = "content_positions", callbacks)]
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
#[model(table = "parents")]
#[has_one(child: ReqChild, foreign_key = parent_id)]
pub struct ReqParent {
    pub id: Id<ReqParent>,
}
crate::ser_model!(ReqParent);

/// `Child`: `belongs_to :parent` with `belongs_to_required_by_default = false`: the column is
/// nullable and the field an `Option`.
#[model(table = "children")]
#[belongs_to(parent: ReqParent, foreign_key = parent_id)]
pub struct ReqChild {
    pub id: Id<ReqChild>,
    pub parent_id: Option<Id<ReqParent>>,
}
crate::ser_model!(ReqChild);

// ---- `touch_later_test.rb`: `Node` and `Tree` with their touching `belongs_to` ------------------

/// `Tree` (`tree.rb`): `updated_at` is stamped by a touch.
#[model(table = "trees")]
pub struct HyTree {
    pub id: Id<HyTree>,
    pub name: Option<String>,
    #[timestamp(updated)]
    pub updated_at: Option<NaiveDateTime>,
}
crate::ser_model!(HyTree);

/// `Node` (`node.rb`): `belongs_to :tree, touch: true`, `belongs_to :parent, class_name: "Node",
/// touch: true, optional: true`.
#[model(table = "nodes")]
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
