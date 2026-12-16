//! Catalog (D1836): migrations and models. STI three levels deep, polymorphic reviews and taggings, counters, touch.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateCatalog;

impl Change for CreateCatalog {
    fn change(&self, s: &mut Schema) {
        s.create_table("departments", |t| {
            t.id();
            t.string("name").limit(30);
            t.integer("products_count").default(0);
            t.integer("reviews_count").default(0);
            t.integer("taggings_count").default(0);
            t.timestamps();
        });
        s.create_table("products", |t| {
            t.id();
            t.big_integer("department_id");
            t.string("name").limit(30);
            t.string("kind").limit(12).null();
            t.integer("price");
            t.integer("stock");
            t.integer("reviews_count").default(0);
            t.integer("taggings_count").default(0);
            t.timestamps();
            t.index(&["department_id"][..]);
            t.foreign_key("department_id", "departments", "id");
        });
        s.create_table("reviews", |t| {
            t.id();
            t.morph("reviewable");
            t.integer("rating");
            t.string("body").limit(40);
            t.timestamps();
        });
        s.create_table("tags", |t| {
            t.id();
            t.string("name").limit(20);
        });
        s.create_table("taggings", |t| {
            t.id();
            t.big_integer("tag_id");
            t.morph("taggable");
            t.index(&["tag_id"][..]);
            t.foreign_key("tag_id", "tags", "id");
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20261210000002, "create_catalog", CreateCatalog),
    )
    .up()
    .await
    .expect("migrate");
}

/// The class names stored in `products.kind`; the base class stores NULL.
#[db_enum]
pub enum Kind {
    #[stored("Media")]
    Media,
    #[stored("Book")]
    Book,
    #[stored("Film")]
    Film,
    #[stored("Gadget")]
    Gadget,
    #[stored("Phone")]
    Phone,
}

#[model]
#[has_many(products: Product, dependent = delete, counter_cache = products_count)]
#[has_many(media: Media, foreign_key = department_id)]
#[has_many(books: Book, foreign_key = department_id)]
#[has_many(phones: Phone, foreign_key = department_id)]
#[has_many(reviews: Review, as = reviewable, dependent = delete, counter_cache = reviews_count)]
#[has_many(taggings: Tagging, as = taggable, dependent = delete, counter_cache = taggings_count)]
#[has_many(tags: Tag, through = taggings, source = tag)]
pub struct Department {
    pub id: Id<Department>,
    pub name: String,
    #[column(default)]
    pub products_count: i32,
    #[column(default)]
    pub reviews_count: i32,
    #[column(default)]
    pub taggings_count: i32,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model(table_name = "products", sti(column = kind))]
#[belongs_to(department: Department, counter_cache = products_count, touch)]
#[has_many(reviews: Review, as = reviewable, dependent = delete, counter_cache = reviews_count)]
#[has_many(taggings: Tagging, as = taggable, dependent = delete, counter_cache = taggings_count)]
#[has_many(tags: Tag, through = taggings, source = tag)]
pub struct Product {
    pub id: Id<Product>,
    pub department_id: Id<Department>,
    pub name: String,
    pub kind: Option<Kind>,
    pub price: i32,
    pub stock: i32,
    #[column(default)]
    pub reviews_count: i32,
    #[column(default)]
    pub taggings_count: i32,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model(table_name = "products", sti(column = kind, kinds = [Kind::Media, Kind::Book, Kind::Film], base = Product))]
#[belongs_to(department: Department, counter_cache = products_count, touch)]
#[has_many(reviews: Review, as = reviewable, dependent = delete, counter_cache = reviews_count)]
#[has_many(taggings: Tagging, as = taggable, dependent = delete, counter_cache = taggings_count)]
#[has_many(tags: Tag, through = taggings, source = tag)]
pub struct Media {
    pub id: Id<Media>,
    pub department_id: Id<Department>,
    pub name: String,
    pub kind: Kind,
    pub price: i32,
    pub stock: i32,
    #[column(default)]
    pub reviews_count: i32,
    #[column(default)]
    pub taggings_count: i32,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model(table_name = "products", sti(column = kind, kinds = [Kind::Book], base = Product))]
#[belongs_to(department: Department, counter_cache = products_count, touch)]
#[has_many(reviews: Review, as = reviewable, dependent = delete, counter_cache = reviews_count)]
#[has_many(taggings: Tagging, as = taggable, dependent = delete, counter_cache = taggings_count)]
#[has_many(tags: Tag, through = taggings, source = tag)]
pub struct Book {
    pub id: Id<Book>,
    pub department_id: Id<Department>,
    pub name: String,
    pub kind: Kind,
    pub price: i32,
    pub stock: i32,
    #[column(default)]
    pub reviews_count: i32,
    #[column(default)]
    pub taggings_count: i32,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model(table_name = "products", sti(column = kind, kinds = [Kind::Film], base = Product))]
#[belongs_to(department: Department, counter_cache = products_count, touch)]
#[has_many(reviews: Review, as = reviewable, dependent = delete, counter_cache = reviews_count)]
#[has_many(taggings: Tagging, as = taggable, dependent = delete, counter_cache = taggings_count)]
#[has_many(tags: Tag, through = taggings, source = tag)]
pub struct Film {
    pub id: Id<Film>,
    pub department_id: Id<Department>,
    pub name: String,
    pub kind: Kind,
    pub price: i32,
    pub stock: i32,
    #[column(default)]
    pub reviews_count: i32,
    #[column(default)]
    pub taggings_count: i32,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model(table_name = "products", sti(column = kind, kinds = [Kind::Gadget, Kind::Phone], base = Product))]
#[belongs_to(department: Department, counter_cache = products_count, touch)]
#[has_many(reviews: Review, as = reviewable, dependent = delete, counter_cache = reviews_count)]
#[has_many(taggings: Tagging, as = taggable, dependent = delete, counter_cache = taggings_count)]
#[has_many(tags: Tag, through = taggings, source = tag)]
pub struct Gadget {
    pub id: Id<Gadget>,
    pub department_id: Id<Department>,
    pub name: String,
    pub kind: Kind,
    pub price: i32,
    pub stock: i32,
    #[column(default)]
    pub reviews_count: i32,
    #[column(default)]
    pub taggings_count: i32,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model(table_name = "products", sti(column = kind, kinds = [Kind::Phone], base = Product))]
#[belongs_to(department: Department, counter_cache = products_count, touch)]
#[has_many(reviews: Review, as = reviewable, dependent = delete, counter_cache = reviews_count)]
#[has_many(taggings: Tagging, as = taggable, dependent = delete, counter_cache = taggings_count)]
#[has_many(tags: Tag, through = taggings, source = tag)]
pub struct Phone {
    pub id: Id<Phone>,
    pub department_id: Id<Department>,
    pub name: String,
    pub kind: Kind,
    pub price: i32,
    pub stock: i32,
    #[column(default)]
    pub reviews_count: i32,
    #[column(default)]
    pub taggings_count: i32,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// What a `products` row is, as Rails' `Product.find` answers.
#[sti_enum(base = Product, kind = Kind, column = kind)]
pub enum AnyProduct {
    #[base]
    Product(Product),
    Media(Media),
    Book(Book),
    Film(Film),
    Gadget(Gadget),
    Phone(Phone),
}

#[model]
pub struct Review {
    pub id: Id<Review>,
    #[polymorphic(Product, Department, counter_cache = reviews_count, touch)]
    pub reviewable: ReviewReviewable,
    pub rating: i32,
    pub body: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
#[has_many(taggings: Tagging, dependent = delete)]
#[has_many(products: Product, through = taggings, source = taggable, source_type = Product)]
#[has_many(departments: Department, through = taggings, source = taggable, source_type = Department)]
pub struct Tag {
    pub id: Id<Tag>,
    pub name: String,
}

#[model]
#[belongs_to(tag: Tag)]
pub struct Tagging {
    pub id: Id<Tagging>,
    pub tag_id: Id<Tag>,
    #[polymorphic(Product, Department, counter_cache = taggings_count)]
    pub taggable: TaggingTaggable,
}
