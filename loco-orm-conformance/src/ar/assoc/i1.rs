//! Unit I1: the models of `associations/inverse_associations_test.rb` (and the inverse rows
//! of the other association files), with `inverse_of = relation` where Rails finds the
//! inverse by name (D110).
//!
//! Rulings (D110):
//! - Rails detects an inverse automatically from the two names; here it is declared on both
//!   sides, as `inverse_of = relation`, and checked at compile time.
//! - `MixedCaseMonkey` has a `human_id` field and no column behind it: the Rails fixture table
//!   has none either (the test only reflects). Nothing here reads or writes it.
//! - `Club::sponsor`, `Club::memberships` and `Sponsor::sponsor_club` declare no inverse, as in
//!   the Rails models they stand for.
//! - An `as =` relation (`Human#polymorphic_face`) answers `has_inverse` (Rails finds the
//!   polymorphic `belongs_to` itself, D264); a `#[polymorphic]` field and a `through` relation do not.
#![allow(missing_docs)]

use loco_orm::prelude::*;
use loco_orm::RelationInfo;

/// A reflection as the oracle records it (`{__reflection, name, active_record}`); nothing is
/// null, an association without an inverse is.
#[must_use]
#[allow(
    clippy::option_if_let_else,
    reason = "the explicit match mirrors the Rails branch being ported"
)]
pub fn reflection(info: Option<RelationInfo>) -> serde_json::Value {
    match info {
        Some(r) => serde_json::json!({
            "__reflection": r.kind,
            "name": r.name,
            "active_record": rails_class(r.model),
        }),
        None => serde_json::Value::Null,
    }
}

/// The Rails class of a model struct: a model in a Ruby module is one struct whose name is the
/// module then the class (`AdminUser` is `Admin::User`), as a Rust struct has no `::`.
fn rails_class(model: &str) -> String {
    match model.strip_prefix("Admin") {
        Some(rest) if rest.starts_with(|c: char| c.is_ascii_uppercase()) => {
            format!("Admin::{rest}")
        }
        _ => model.to_string(),
    }
}

/// `Admin::Account` (`admin/account.rb`): `has_many :users`, its inverse found by name.
#[model(table_name = "admin_accounts")]
#[has_many(users: AdminUser, foreign_key = account_id, inverse_of = account)]
pub struct AdminAccount {
    pub id: Id<AdminAccount>,
    pub name: Option<String>,
}
crate::ser_model!(AdminAccount);

/// `Admin::User` (`admin/user.rb`): `belongs_to :account`.
#[model(table_name = "admin_users")]
#[belongs_to(account: AdminAccount, inverse_of = users)]
pub struct AdminUser {
    pub id: Id<AdminUser>,
    pub name: Option<String>,
    pub account_id: Option<Id<AdminAccount>>,
}
crate::ser_model!(AdminUser);

/// `humans` (`human.rb`): `has_one :face`, `has_many :interests`, `has_one :mixed_case_monkey`.
#[model(table_name = "humans")]
#[has_one(face: Face, foreign_key = human_id, inverse_of = human)]
#[has_many(interests: Interest, foreign_key = human_id, inverse_of = human)]
#[has_one(mixed_case_monkey: MixedCaseMonkey, foreign_key = human_id, inverse_of = human)]
#[has_one(polymorphic_face: Face, as = polymorphic_human)]
#[has_one(polymorphic_face_without_inverse: Face, as = poly_human_without_inverse)]
pub struct Human {
    pub id: Id<Human>,
    pub name: Option<String>,
}
crate::ser_model!(Human);

/// `faces` (`face.rb`): `belongs_to :human`.
#[model(table_name = "faces")]
#[belongs_to(human: Human, inverse_of = face)]
pub struct Face {
    pub id: Id<Face>,
    pub description: Option<String>,
    pub human_id: Option<Id<Human>>,
    /// `belongs_to :poly_human_without_inverse, polymorphic: true`, the `as:` side of
    /// `Human#polymorphic_face_without_inverse`.
    #[polymorphic(Human)]
    pub poly_human_without_inverse: Option<FacePolyHumanWithoutInverse>,
    /// `belongs_to :polymorphic_human, polymorphic: true, inverse_of: :polymorphic_face`.
    #[polymorphic(Human)]
    pub polymorphic_human: Option<FacePolymorphicHuman>,
    /// `belongs_to :puzzled_polymorphic_human, polymorphic: true, inverse_of:
    /// :puzzled_polymorphic_face`, an inverse no class declares (reading it is fine).
    #[polymorphic(Human)]
    pub puzzled_polymorphic_human: Option<FacePuzzledPolymorphicHuman>,
    /// `belongs_to :super_human, polymorphic: true`.
    #[polymorphic(Human)]
    pub super_human: Option<FaceSuperHuman>,
}
crate::ser_model!(Face);

/// `interests` (`interest.rb`): `belongs_to :human`.
#[model(table_name = "interests")]
#[belongs_to(human: Human, inverse_of = interests)]
pub struct Interest {
    pub id: Id<Interest>,
    pub topic: Option<String>,
    pub human_id: Option<Id<Human>>,
}
crate::ser_model!(Interest);

/// `Human` for the callback rows (`Interest.after_find`/`after_initialize` reading `human`, L678/L688).
#[model(table_name = "humans")]
#[has_many(interests: CbInterest, foreign_key = human_id, inverse_of = human)]
pub struct CbHuman {
    pub id: Id<CbHuman>,
    pub name: Option<String>,
}
crate::ser_model!(CbHuman);

thread_local! {
    static FOUND: std::cell::Cell<(usize, bool)> = const { std::cell::Cell::new((0, true)) };
    static INITIALIZED: std::cell::Cell<(usize, bool)> = const { std::cell::Cell::new((0, true)) };
}

/// `Interest` with `after_find { raise unless association(:human).loaded? && human.present? }` and the same
/// `after_initialize`: each callback counts its calls and whether the owner it was given is the row's own
/// (`human_id`).
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#[model(table_name = "interests", callbacks)]
#[belongs_to(human: CbHuman, inverse_of = interests)]
pub struct CbInterest {
    pub id: Id<CbInterest>,
    pub topic: Option<String>,
    pub human_id: Option<Id<CbHuman>>,
}
crate::ser_model!(CbInterest);

impl Callbacks for CbInterest {
    fn callbacks(chain: &mut Chain<Self>) {
        chain.after_find_with(Self::human, |row, human| {
            FOUND.with(|c| {
                let (n, ok) = c.get();
                c.set((n + 1, ok && row.human_id == Some(human.id)));
            });
        });
        chain.after_initialize_with(Self::human, |row, human| {
            INITIALIZED.with(|c| {
                let (n, ok) = c.get();
                c.set((n + 1, ok && row.human_id == Some(human.id)));
            });
        });
    }
}

/// The `after_find` calls since the last take: how many ran and whether each saw its own owner.
#[must_use]
pub fn take_found() -> (usize, bool) {
    FOUND.with(|c| c.replace((0, true)))
}

/// The `after_initialize` calls since the last take.
#[must_use]
pub fn take_initialized() -> (usize, bool) {
    INITIALIZED.with(|c| c.replace((0, true)))
}

/// `mixed_case_monkeys` (`mixed_case_monkey.rb`): `belongs_to :human`. The table has no
/// `human_id`; only the reflection is read.
#[model(table_name = "mixed_case_monkeys")]
#[belongs_to(human: Human, inverse_of = mixed_case_monkey)]
pub struct MixedCaseMonkey {
    #[primary_key]
    #[column(name = "monkeyID")]
    pub monkey_id: i64,
    pub human_id: Option<Id<Human>>,
}
crate::ser_model!(MixedCaseMonkey);

/// `cars` (`car.rb`): `has_one :bulb`.
#[model(table_name = "cars")]
#[has_one(bulb: Bulb, foreign_key = car_id, inverse_of = car)]
pub struct Car {
    pub id: Id<Car>,
    pub name: Option<String>,
}
crate::ser_model!(Car);

/// `default_scope { where(name: "defaulty") }` (`bulb.rb`).
fn defaulty(q: Query<Bulb>) -> Query<Bulb> {
    q.filter(Bulb::name.eq("defaulty"))
}

/// `bulbs` (`bulb.rb`): `belongs_to :car`.
#[model(table_name = "bulbs", default_scope = defaulty)]
#[belongs_to(car: Car, inverse_of = bulb)]
pub struct Bulb {
    #[column(name = "ID")]
    pub id: Id<Bulb>,
    pub car_id: Option<Id<Car>>,
    pub name: Option<String>,
}
crate::ser_model!(Bulb);

/// `posts` (`post.rb`): `has_many :comments`.
#[model(table_name = "posts")]
#[has_many(comments: Comment, foreign_key = post_id, inverse_of = post)]
#[belongs_to(author: Author, inverse_of = posts)]
pub struct Post {
    pub id: Id<Post>,
    pub title: String,
    pub author_id: Option<Id<Author>>,
}
crate::ser_model!(Post);

/// `SpecialPost < Post` (reflection only: Rails inherits `Post`'s `author`, here it is declared again; the
/// STI filter is not applied, the row only reflects).
#[model(table_name = "posts")]
#[belongs_to(author: Author, inverse_of = special_posts)]
pub struct SpecialPost {
    pub id: Id<SpecialPost>,
    pub title: String,
    pub author_id: Option<Id<Author>>,
}
crate::ser_model!(SpecialPost);

/// `authors` (`author.rb`): `has_many :posts`, `has_many :special_posts`.
#[model(table_name = "authors")]
#[has_many(posts: Post, foreign_key = author_id, inverse_of = author)]
#[has_many(special_posts: SpecialPost, foreign_key = author_id, inverse_of = author)]
pub struct Author {
    pub id: Id<Author>,
    pub name: String,
}
crate::ser_model!(Author);

/// `comments` (`comment.rb`): `belongs_to :post`, `has_many :ratings`.
#[model(table_name = "comments")]
#[belongs_to(post: Post, inverse_of = comments)]
#[has_many(ratings: Rating, foreign_key = comment_id, inverse_of = comment)]
pub struct Comment {
    pub id: Id<Comment>,
    pub post_id: Id<Post>,
    pub body: String,
}
crate::ser_model!(Comment);

/// `ratings` (`rating.rb`): `belongs_to :comment`.
#[model(table_name = "ratings")]
#[belongs_to(comment: Comment, inverse_of = ratings)]
pub struct Rating {
    pub id: Id<Rating>,
    pub comment_id: Option<Id<Comment>>,
    pub value: Option<i32>,
}
crate::ser_model!(Rating);

/// `users` (`user.rb`): `has_one :room` (its inverse is `Room#user`) and
/// `has_one :owned_room, foreign_key: :owner_id` (none).
#[model(table_name = "users")]
#[has_one(room: Room, foreign_key = user_id, inverse_of = user)]
#[has_one(owned_room: Room, foreign_key = owner_id)]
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

/// `rooms` (`room.rb`): `belongs_to :user`, `belongs_to :owner, class_name: "User"`.
#[model(table_name = "rooms")]
#[belongs_to(user: User, inverse_of = room)]
#[belongs_to(owner: User, foreign_key = owner_id)]
pub struct Room {
    pub id: Id<Room>,
    pub user_id: Option<Id<User>>,
    pub owner_id: Option<Id<User>>,
    pub landlord_id: Option<i64>,
    pub tenant_id: Option<i64>,
}
crate::ser_model!(Room);

/// `clubs` (`club.rb`): `has_one :sponsor`, `has_many :memberships`, both without an inverse.
#[model(table_name = "clubs")]
#[has_one(sponsor: Sponsor, foreign_key = club_id)]
#[has_many(memberships: Membership, foreign_key = club_id)]
#[has_many(members: IMember, through = memberships, source = member)]
pub struct Club {
    pub id: Id<Club>,
    pub name: Option<String>,
}
crate::ser_model!(Club);

/// `sponsors` (`sponsor.rb`): `belongs_to :sponsor_club, class_name: "Club"`.
#[model(table_name = "sponsors")]
#[belongs_to(sponsor_club: Club, foreign_key = club_id)]
pub struct Sponsor {
    pub id: Id<Sponsor>,
    pub club_id: Option<Id<Club>>,
    /// `belongs_to :sponsor, polymorphic: true`.
    #[polymorphic(Club)]
    pub sponsor: Option<SponsorSponsor>,
}
crate::ser_model!(Sponsor);

/// `memberships` (`membership.rb`), the key and the club.
#[model(table_name = "memberships")]
#[belongs_to(club: Club)]
#[belongs_to(member: IMember)]
pub struct Membership {
    pub id: Id<Membership>,
    pub club_id: Option<Id<Club>>,
    pub member_id: Option<Id<IMember>>,
}
crate::ser_model!(Membership);

/// `members` (`member.rb`), only as the target of `Club#members`.
#[model(table_name = "members")]
pub struct IMember {
    pub id: Id<IMember>,
    pub name: Option<String>,
}
crate::ser_model!(IMember);
