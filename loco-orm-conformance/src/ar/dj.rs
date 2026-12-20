//! Unit DJ (D231): the models of `has_many_through_disable_joins_associations_test` and
//! `has_one_through_disable_joins_associations_test`. `disable_joins` reads a `through` relation
//! one statement per link; the joined twin of each relation is declared beside it.
#![allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#![allow(missing_docs)]

use loco_orm::prelude::*;

/// `Author` (`author.rb`): the joined and the `disable_joins` through relations.
#[model(table_name = "authors")]
#[has_many(posts: Post, foreign_key = author_id)]
#[has_many(comments: CommentPlain, through = posts, source = plain_comments)]
#[has_many(no_joins_comments: CommentPlain, through = posts, source = plain_comments, disable_joins)]
#[has_many(comments_with_foreign_key: CommentPlain, through = posts, source = plain_comments)]
#[has_many(no_joins_comments_with_foreign_key: CommentPlain, through = posts, source = plain_comments, disable_joins)]
#[has_many(comments_with_order: Comment, through = posts, source = comments,
    scope = |q| q.order(Comment::post_id.desc()))]
#[has_many(members: Member, through = comments_with_order, source = origin, source_type = Member)]
#[has_many(no_joins_members: Member, through = comments_with_order, source = origin, source_type = Member, disable_joins)]
#[has_many(ordered_members: Member, through = comments_with_order, source = origin, source_type = Member,
    scope = |q| q.order(Member::id.desc()))]
#[has_many(no_joins_ordered_members: Member, through = comments_with_order, source = origin, source_type = Member,
    disable_joins, scope = |q| q.order(Member::id.desc()))]
#[has_many(ratings: Rating, through = comments, source = ratings)]
#[has_many(good_ratings: Rating, through = comments, source = ratings,
    scope = |q| q.filter(Rating::value.gt(5)).order(Rating::id))]
#[has_many(no_joins_ratings: Rating, through = no_joins_comments, source = ratings, disable_joins)]
#[has_many(no_joins_good_ratings: Rating, through = comments, source = ratings, disable_joins,
    scope = |q| q.filter(Rating::value.gt(5)).order(Rating::id))]
pub struct Author {
    pub id: Id<Author>,
    pub name: String,
    pub author_address_id: Option<i64>,
    pub author_address_extra_id: Option<i64>,
    pub organization_id: Option<String>,
    pub owned_essay_id: Option<String>,
    pub published_author_id: Option<i32>,
}
crate::ser_model!(Author);

/// `Post` (`post.rb`).
#[model(table_name = "posts")]
#[belongs_to(author: Author)]
#[has_many(comments: Comment, foreign_key = post_id)]
#[has_many(plain_comments: CommentPlain, foreign_key = post_id)]
pub struct Post {
    pub id: Id<Post>,
    pub author_id: Option<Id<Author>>,
    pub title: String,
    pub body: String,
    #[column(name = "type")]
    pub type_: Option<String>,
    #[column(default)]
    pub legacy_comments_count: Option<i32>,
    #[column(default)]
    pub taggings_with_delete_all_count: Option<i32>,
    #[column(default)]
    pub taggings_with_destroy_count: Option<i32>,
    #[column(default)]
    pub tags_count: Option<i32>,
    #[column(default)]
    pub indestructible_tags_count: Option<i32>,
    #[column(default)]
    pub tags_with_destroy_count: Option<i32>,
    #[column(default)]
    pub tags_with_nullify_count: Option<i32>,
    pub deleted_at: Option<NaiveDateTime>,
}
crate::ser_model!(Post);

/// `Comment` (`comment.rb`): `belongs_to :origin, polymorphic: true`, `has_many :ratings`.
#[model(table_name = "comments")]
#[belongs_to(post: Post)]
pub struct Comment {
    pub id: Id<Comment>,
    pub post_id: Id<Post>,
    pub body: String,
    #[column(name = "type")]
    pub type_: Option<String>,
    #[column(default)]
    pub label: Option<i32>,
    #[column(default)]
    pub tags_count: Option<i32>,
    #[column(default)]
    pub children_count: Option<i32>,
    pub parent_id: Option<i32>,
    pub author_type: Option<String>,
    pub author_id: Option<i64>,
    pub resource_id: Option<String>,
    pub resource_type: Option<String>,
    #[polymorphic(Member)]
    pub origin: Option<CommentOrigin>,
    pub developer_id: Option<i32>,
    #[timestamp(none)]
    pub updated_at: Option<NaiveDateTime>,
    pub deleted_at: Option<NaiveDateTime>,
    pub comments: Option<i32>,
    pub company: Option<i32>,
}
crate::ser_model!(Comment);

/// `Comment` read without its polymorphic `origin`: the columns in the schema's order
/// (`origin_id`, `origin_type`), which is what a `SELECT comments.*` of Rails means.
#[model(table_name = "comments")]
#[belongs_to(post: Post)]
#[has_many(ratings: Rating, foreign_key = comment_id)]
pub struct CommentPlain {
    pub id: Id<CommentPlain>,
    pub post_id: Id<Post>,
    pub body: String,
    #[column(name = "type")]
    pub type_: Option<String>,
    #[column(default)]
    pub label: Option<i32>,
    #[column(default)]
    pub tags_count: Option<i32>,
    #[column(default)]
    pub children_count: Option<i32>,
    pub parent_id: Option<i32>,
    pub author_type: Option<String>,
    pub author_id: Option<i64>,
    pub resource_id: Option<String>,
    pub resource_type: Option<String>,
    pub origin_id: Option<i32>,
    pub origin_type: Option<String>,
    pub developer_id: Option<i32>,
    #[timestamp(none)]
    pub updated_at: Option<NaiveDateTime>,
    pub deleted_at: Option<NaiveDateTime>,
    pub comments: Option<i32>,
    pub company: Option<i32>,
}
crate::ser_model!(CommentPlain);

/// `Rating` (`rating.rb`).
#[model(table_name = "ratings")]
#[belongs_to(comment: CommentPlain)]
pub struct Rating {
    pub id: Id<Rating>,
    pub comment_id: Option<Id<CommentPlain>>,
    pub value: Option<i32>,
}
crate::ser_model!(Rating);

/// `Member` (`member.rb`).
#[model(table_name = "members")]
#[belongs_to(member_type: MemberType)]
pub struct Member {
    pub id: Id<Member>,
    pub name: Option<String>,
    pub member_type_id: Option<Id<MemberType>>,
    pub admittable_type: Option<String>,
    pub admittable_id: Option<i64>,
}
crate::ser_model!(Member);

/// `MemberType` (`member_type.rb`).
#[model(table_name = "member_types")]
pub struct MemberType {
    pub id: Id<MemberType>,
    pub name: Option<String>,
}
crate::ser_model!(MemberType);

// ---- composite keys: `Cpk::Author#no_joins_orders` ----------------------------------------------

/// `Cpk::Author` (`cpk/author.rb`): `has_many :ordered_books, -> { order(id: :desc) }`,
/// `has_many :orders, through: :ordered_books`, and the same with `disable_joins`.
#[model(table_name = "cpk_authors")]
#[has_many(ordered_books: CpkBook, foreign_key = author_id, scope = |q| q.order(CpkBook::id.desc()))]
#[has_many(orders: CpkOrder, through = ordered_books, source = order)]
#[has_many(no_joins_orders: CpkOrder, through = ordered_books, source = order, disable_joins)]
pub struct CpkAuthor {
    pub id: Id<CpkAuthor>,
    pub name: Option<String>,
}
crate::ser_model!(CpkAuthor);

/// `Cpk::Book`: keyed by `(author_id, id)`; `belongs_to :order, foreign_key: [:shop_id,
/// :order_id], counter_cache: true, touch: true`.
#[model(table_name = "cpk_books", primary_key = (author_id, id))]
#[belongs_to(order: CpkOrder, foreign_key = (shop_id, order_id), counter_cache = books_count, touch)]
pub struct CpkBook {
    pub author_id: Id<CpkAuthor>,
    pub id: i32,
    pub title: Option<String>,
    pub revision: Option<i32>,
    pub order_id: Option<i64>,
    pub shop_id: Option<i32>,
}
crate::ser_model!(CpkBook);

/// `Cpk::Order`: keyed by `(shop_id, id)`.
#[model(table_name = "cpk_orders", primary_key = (shop_id, id))]
pub struct CpkOrder {
    pub shop_id: i32,
    #[column(default)]
    pub id: i64,
    pub status: Option<String>,
    #[column(default)]
    pub books_count: Option<i32>,
    #[timestamp(created)]
    pub created_at: NaiveDateTime,
    #[timestamp(updated)]
    pub updated_at: NaiveDateTime,
}
crate::ser_model!(CpkOrder);

// ---- `has_one … through` with `disable_joins` -----------------------------------------------------

/// The models of `has_one_through_disable_joins_associations_test`.
pub mod one {
    #![allow(missing_docs)]
    use loco_orm::prelude::*;

    /// `Member` (`member.rb`): `has_one :organization, through: :member_detail`, `has_one :club,
    /// through: :current_membership` (an STI subclass: `type = 1`), each with a `disable_joins` twin.
    #[model(table_name = "members")]
    #[has_one(member_detail: MemberDetail, foreign_key = member_id)]
    #[has_one(organization: Organization, through = member_detail, source = organization)]
    #[has_one(organization_without_joins: Organization, through = member_detail, source = organization, disable_joins)]
    #[has_one(current_membership: Membership, foreign_key = member_id,
        scope = |q| q.filter(Membership::type_.eq(1)))]
    #[has_one(club: Club, through = current_membership, source = club)]
    #[has_one(club_without_joins: Club, through = current_membership, source = club, disable_joins)]
    pub struct Member {
        pub id: Id<Member>,
        pub name: Option<String>,
        pub member_type_id: Option<i64>,
        pub admittable_type: Option<String>,
        pub admittable_id: Option<i64>,
    }
    crate::ser_model!(Member);

    /// `MemberDetail`: `belongs_to :member`, `belongs_to :organization`.
    #[model(table_name = "member_details")]
    #[belongs_to(member: Member)]
    #[belongs_to(organization: Organization)]
    pub struct MemberDetail {
        pub id: Id<MemberDetail>,
        pub member_id: Option<Id<Member>>,
        pub organization_id: Option<Id<Organization>>,
        pub extra_data: Option<String>,
    }
    crate::ser_model!(MemberDetail);

    /// `Organization`.
    #[model(table_name = "organizations")]
    pub struct Organization {
        pub id: Id<Organization>,
        pub name: Option<String>,
    }
    crate::ser_model!(Organization);

    /// `Membership`: `belongs_to :club`.
    #[model(table_name = "memberships")]
    #[belongs_to(club: Club)]
    pub struct Membership {
        pub id: Id<Membership>,
        pub joined_on: Option<NaiveDateTime>,
        pub club_id: Option<Id<Club>>,
        pub member_id: Option<Id<Member>>,
        #[column(default)]
        pub favorite: Option<bool>,
        #[column(name = "type")]
        pub type_: Option<i32>,
        #[timestamp(none)]
        pub created_at: Option<NaiveDateTime>,
        #[timestamp(none)]
        pub updated_at: Option<NaiveDateTime>,
    }
    crate::ser_model!(Membership);

    /// `Club`.
    #[model(table_name = "clubs")]
    pub struct Club {
        pub id: Id<Club>,
        pub name: Option<String>,
        pub category_id: Option<i32>,
    }
    crate::ser_model!(Club);

    /// The class names stored in `companies.type` for `Firm` and its subclass `Agency`.
    #[db_enum]
    pub enum WhichFirm {
        #[stored("Firm")]
        Firm,
        #[stored("Agency")]
        Agency,
    }

    /// `Firm < Company`: `has_one :lead_developer, class_name: "Developer"`.
    #[model(table_name = "companies", sti(column = type_, kinds = [WhichFirm::Firm, WhichFirm::Agency]))]
    #[has_one(lead_developer: Developer, foreign_key = firm_id)]
    pub struct Firm {
        pub id: Id<Firm>,
        #[column(name = "type")]
        pub type_: WhichFirm,
        pub firm_id: Option<i64>,
        pub firm_name: Option<String>,
        pub name: Option<String>,
        pub client_of: Option<i64>,
        #[column(default)]
        pub rating: Option<i64>,
        pub account_id: Option<i32>,
        #[column(default)]
        pub description: Option<String>,
        #[column(default)]
        pub status: Option<i32>,
    }
    crate::ser_model!(Firm);

    /// `Developer`: `belongs_to :firm`.
    #[model(table_name = "developers")]
    pub struct Developer {
        pub id: Id<Developer>,
        pub name: Option<String>,
        #[column(default)]
        pub salary: Option<i32>,
        pub firm_id: Option<Id<Firm>>,
        pub mentor_id: Option<i32>,
        pub legacy_created_at: Option<NaiveDateTime>,
        pub legacy_updated_at: Option<NaiveDateTime>,
        pub legacy_created_on: Option<NaiveDateTime>,
        pub legacy_updated_on: Option<NaiveDateTime>,
    }
    /// Rails' `Developer` also carries a `last_name` attribute no stored column backs.
    impl crate::ser::Ser for Developer {
        fn ser(&self) -> serde_json::Value {
            let mut v = crate::ser::record(self);
            v["attributes"]["last_name"] = serde_json::Value::Null;
            v
        }
    }

    /// `Project`: `belongs_to :firm`, `has_one :lead_developer, through: :firm`.
    #[model(table_name = "projects")]
    #[belongs_to(firm: Firm)]
    #[has_one(lead_developer: Developer, through = firm, source = lead_developer)]
    #[has_one(lead_developer_disable_joins: Developer, through = firm, source = lead_developer, disable_joins)]
    pub struct Project {
        pub id: Id<Project>,
        pub name: Option<String>,
        #[column(name = "type")]
        pub type_: Option<String>,
        pub firm_id: Option<Id<Firm>>,
        pub mentor_id: Option<i32>,
    }
    crate::ser_model!(Project);
}

// ---- habtm rows of `has_and_belongs_to_many_associations_test` -----------------------------------

/// The models of `test_custom_join_table` and `test_association_name_is_the_same_as_join_table_name`.
pub mod habtm {
    #![allow(missing_docs)]
    use loco_orm::prelude::*;

    /// `Vertex` (`vertex.rb`): `has_and_belongs_to_many :sources, class_name: "Vertex", join_table:
    /// "edges", foreign_key: "sink_id", association_foreign_key: "source_id"`.
    #[model(table_name = "vertices")]
    #[has_and_belongs_to_many(
        sources: Vertex,
        join_table = "edges",
        foreign_key = "sink_id",
        association_foreign_key = "source_id"
    )]
    pub struct Vertex {
        pub id: Id<Vertex>,
    }

    /// `User` (`user.rb`): `has_and_belongs_to_many :jobs_pool, class_name: "Job", join_table:
    /// "jobs_pool"`: the relation has the join table's own name.
    #[model(table_name = "users")]
    #[has_and_belongs_to_many(jobs_pool: Job, join_table = "jobs_pool")]
    pub struct User {
        pub id: Id<User>,
        pub token: Option<String>,
        pub auth_token: Option<String>,
        pub password_digest: Option<String>,
        pub recovery_password_digest: Option<String>,
        #[timestamp(none)]
        pub created_at: Option<NaiveDateTime>,
        #[timestamp(none)]
        pub updated_at: Option<NaiveDateTime>,
    }
    crate::ser_model!(User);

    /// `Job`.
    #[model(table_name = "jobs")]
    pub struct Job {
        pub id: Id<Job>,
        pub ideal_reference_id: Option<i32>,
    }
    crate::ser_model!(Job);
}
