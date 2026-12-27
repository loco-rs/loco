//! Unit CB (D1200): the models of the `reflection-inverse` rows.
//!
//! Rails finds the inverse of a scoped association only when `automatic_scope_inversing` is on;
//! here an inverse is declared (`inverse_of = ..`), so the declaration stands for that flag. A
//! `scope = ..` on the declaring side leaves the other side's reflection as it is.

use loco_orm::prelude::*;

/// `companies` (`company.rb`): `has_many :special_contracts, -> { where.not(developer_id: nil) }`.
#[model(table_name = "companies")]
#[has_many(special_contracts: SpecialContract, foreign_key = company_id, scope = |q| q.filter(SpecialContract::developer_id.is_not_null()), inverse_of = company)]
pub struct Company {
    pub id: Id<Company>,
    pub name: Option<String>,
}
crate::ser_model!(Company);

/// `contracts` (`contract.rb`, `SpecialContract`): `belongs_to :company`, unscoped.
#[model(table_name = "contracts")]
#[belongs_to(company: Company, foreign_key = company_id)]
pub struct SpecialContract {
    pub id: Id<SpecialContract>,
    pub developer_id: Option<i64>,
    pub company_id: Option<Id<Company>>,
}
crate::ser_model!(SpecialContract);

/// `authors` (`author.rb`): `has_one :post` and `has_one :recent_post, -> { order(id: :desc) }`.
#[model(table_name = "authors")]
#[has_one(post: Post, foreign_key = author_id, inverse_of = author)]
#[has_one(recent_post: Post, foreign_key = author_id, scope = |q| q.order(Post::id.desc()), inverse_of = author)]
pub struct Author {
    pub id: Id<Author>,
    pub name: Option<String>,
}
crate::ser_model!(Author);

/// `posts` (`post.rb`): `belongs_to :author`, unscoped; its inverse is `Author#post`.
#[model(table_name = "posts")]
#[belongs_to(author: Author, foreign_key = author_id, inverse_of = post)]
pub struct Post {
    pub id: Id<Post>,
    pub author_id: Option<Id<Author>>,
    pub title: Option<String>,
}
crate::ser_model!(Post);

/// `books` (`book.rb`): `has_many :subscriptions`, unscoped.
#[model(table_name = "books")]
#[has_many(subscriptions: Subscription, foreign_key = book_id)]
pub struct Book {
    pub id: Id<Book>,
    #[column(default)]
    pub author_visibility: Option<i32>,
}
crate::ser_model!(Book);

/// `subscriptions` (`subscription.rb`): `belongs_to :book, -> { author_visibility_visible }`.
#[model(table_name = "subscriptions")]
#[belongs_to(book: Book, foreign_key = book_id, scope = |q| q.filter(Book::author_visibility.eq(0)))]
pub struct Subscription {
    pub id: Id<Subscription>,
    pub subscriber_id: Option<String>,
    pub book_id: Option<Id<Book>>,
}
crate::ser_model!(Subscription);
