//! The bookstore of guide §3 (basics.md): the models the guide examples use.
//! Not public API; the guide's doctests import it as `loco_orm::guide::bookstore::*`.
#![allow(missing_docs)]

use crate::expr::*;
use crate::prelude::*;
use crate::query::{exists, not_exists, select};

#[db_enum(text)]
pub enum OrderStatus {
    BeingPackaged,
    Shipped,
    Complete,
    Cancelled,
}

// `#[db_enum(int)]` is planned (deferred: db-enum-int); the guide's text form stands in.
#[db_enum(text)]
pub enum ReviewState {
    NotReviewed,
    Published,
    Hidden,
}

#[model]
#[has_one(account: Account)]
#[has_many(books: Book)]
pub struct Supplier {
    pub id: Id<Supplier>,
    pub name: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
#[belongs_to(supplier: Supplier)]
pub struct Account {
    pub id: Id<Account>,
    pub supplier_id: Id<Supplier>,
    pub account_number: String,
}

#[model]
#[has_many(books: Book)]
#[has_one(picture: Picture, as = imageable)]
pub struct Author {
    pub id: Id<Author>,
    pub first_name: String,
    pub last_name: String,
    pub title: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
#[belongs_to(author: Author)]
#[belongs_to(supplier: Supplier)]
#[has_many(reviews: Review)]
#[has_many(line_items: LineItem)]
#[has_many(orders: Order, through = line_items)]
#[has_many(taggings: Tagging)]
#[has_many(tags: Tag, through = taggings)]
#[has_many(pictures: Picture, as = imageable)]
pub struct Book {
    pub id: Id<Book>,
    pub author_id: Id<Author>,
    pub supplier_id: Id<Supplier>,
    #[validate(length(min = 1, max = 200))]
    pub title: String,
    pub year_published: i32,
    pub isbn: String,
    #[column(decimal(10, 2))]
    pub price: Decimal,
    #[column(default)]
    pub out_of_print: bool,
    #[column(default)]
    pub views: i32,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
#[has_many(orders: Order)]
#[has_many(reviews: Review)]
pub struct Customer {
    pub id: Id<Customer>,
    pub first_name: String,
    pub last_name: String,
    pub email: String,
    #[column(default)]
    pub visits: i32,
    #[column(default)]
    pub orders_count: i32,
    #[lock_version]
    pub lock_version: i32,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
#[belongs_to(customer: Customer)]
#[has_many(line_items: LineItem)]
#[has_many(books: Book, through = line_items)]
pub struct Order {
    pub id: Id<Order>,
    pub customer_id: Id<Customer>,
    pub status: OrderStatus,
    #[column(decimal(10, 2))]
    pub total: Decimal,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
#[belongs_to(order: Order)]
#[belongs_to(book: Book)]
pub struct LineItem {
    pub id: Id<LineItem>,
    pub order_id: Id<Order>,
    pub book_id: Id<Book>,
    #[column(default)]
    pub quantity: i32,
}

#[model]
#[belongs_to(customer: Customer)]
#[belongs_to(book: Book)]
pub struct Review {
    pub id: Id<Review>,
    pub customer_id: Id<Customer>,
    pub book_id: Id<Book>,
    pub body: Option<String>,
    #[validate(range(min = 1, max = 5))]
    pub rating: i32,
    pub state: ReviewState,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct Picture {
    pub id: Id<Picture>,
    #[morph_to(Author, Book)]
    pub imageable: Imageable,
    pub name: String,
}

#[model]
#[belongs_to(manager: Employee)]
#[has_many(subordinates: Employee, foreign_key = manager_id)]
pub struct Employee {
    pub id: Id<Employee>,
    pub manager_id: Option<Id<Employee>>,
    pub name: String,
}

#[model]
#[has_many(taggings: Tagging)]
#[has_many(books: Book, through = taggings)]
pub struct Tag {
    pub id: Id<Tag>,
    pub name: String,
}

// A composite key is planned (deferred: composite-keys); the check model has an `id`.
#[model]
#[belongs_to(book: Book)]
#[belongs_to(tag: Tag)]
pub struct Tagging {
    pub id: Id<Tagging>,
    pub book_id: Id<Book>,
    pub tag_id: Id<Tag>,
}

// `Shop` and `Item` of `tests/q_features.rs`, used by querying.md §3.5 onwards.
#[model(table = "q_shops")]
#[has_many(items: Item)]
pub struct Shop {
    pub id: Id<Shop>,
    pub name: String,
}

#[model(table = "q_items")]
#[belongs_to(shop: Shop)]
pub struct Item {
    pub id: Id<Item>,
    pub shop_id: Id<Shop>,
    pub name: String,
    pub note: Option<String>,
    pub price: i32,
    pub flags: i32,
    #[column(default)]
    pub stock: i32,
}
