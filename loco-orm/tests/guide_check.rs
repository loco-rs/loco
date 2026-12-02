//! Compile check of the guide examples (scratch; never committed).
#![allow(
    dead_code, unused_variables, unused_imports, unused_mut,
    clippy::all, clippy::pedantic, clippy::nursery
)]

use loco_orm::prelude::*;
use loco_orm::raw;

mod bookstore {
    use loco_orm::prelude::*;

    #[db_enum(text)]
    pub enum OrderStatus { BeingPackaged, Shipped, Complete, Cancelled }

    #[db_enum(text)]
    pub enum ReviewState { NotReviewed, Published, Hidden }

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
    #[has_many(taggings: Tagging)]
    pub struct Book {
        pub id: Id<Book>,
        pub author_id: Id<Author>,
        pub supplier_id: Id<Supplier>,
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
        pub created_at: Timestamp,
        pub updated_at: Timestamp,
    }

    #[model]
    #[belongs_to(customer: Customer)]
    #[has_many(line_items: LineItem)]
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
    pub struct Tag {
        pub id: Id<Tag>,
        pub name: String,
    }

    #[model]
    #[belongs_to(book: Book)]
    #[belongs_to(tag: Tag)]
    pub struct Tagging {
        pub id: Id<Tagging>,
        pub book_id: Id<Book>,
        pub tag_id: Id<Tag>,
    }
}
use bookstore::*;

// ---- basics
pub async fn b_create(db: &Db, author: Author, supplier: Supplier) -> Result<()> {
    let book: Book = Book::new()
        .author_id(author.id)
        .supplier_id(supplier.id)
        .title("The Rust Programming Language")
        .year_published(2018)
        .isbn("978-1593278281")
        .price(Decimal::new(3995, 2))
        .create(db)
        .await?;
    assert!(!book.out_of_print);
    Ok(())
}

pub async fn b_read(db: &Db, id: Id<Book>) -> Result<()> {
    let all: Vec<Book> = Book::all(db).await?;
    let first: Option<Book> = Book::query().first(db).await?;
    let book: Book = Book::find(id, db).await?;
    let found: Option<Book> = Book::find_by(Book::isbn.eq("978-1593278281"), db).await?;
    let found: Book = Book::find_by_or_not_found(Book::isbn.eq("978-1593278281"), db).await?;
    let recent: Vec<Book> = Book::filter(Book::year_published.ge(2020) & Book::out_of_print.eq(false))
        .order_by(Book::created_at.desc())
        .limit(10)
        .all(db)
        .await?;
    Ok(())
}

pub async fn b_update(db: &Db, book: Book) -> Result<()> {
    let book: Book = book.change()
        .title("The Rust Programming Language, 2nd edition")
        .year_published(2023)
        .update(db)
        .await?;
    let n: u64 = Book::filter(Book::year_published.lt(1950))
        .change()
        .out_of_print(true)
        .update_all(db)
        .await?;
    let none: u64 = Book::query().all_rows().change().out_of_print(true).update_all(db).await?;
    Ok(())
}
pub async fn b_update2(db: &Db, book: Book) -> Result<()> {
    let book = book.change().views(Book::views + 1).update(db).await?;
    Ok(())
}
pub async fn b_delete(db: &Db, book: Book) -> Result<()> {
    book.delete(db).await?;
    let removed: u64 = Review::filter(Review::state.eq(ReviewState::Hidden)).delete_all(db).await?;
    Ok(())
}
pub async fn b_tx(db: &Db, customer: Customer, book: Book) -> Result<()> {
    let order: Order = db.transaction(async |tx| {
        let order = Order::new()
            .customer_id(customer.id)
            .status(OrderStatus::BeingPackaged)
            .total(book.price)
            .create(tx)
            .await?;
        LineItem::new().order_id(order.id).book_id(book.id).quantity(1).create(tx).await?;
        Ok(order)
    }).await?;
    Ok(())
}
pub async fn b_assoc(db: &Db, author: Author) -> Result<()> {
    let books: Vec<Book> = author.related(Author::books).order_by(Book::title).all(db).await?;
    let authors = Author::query().with(Author::books).all(db).await?;
    for a in &authors {
        println!("{} wrote {} books", a.last_name, a.books().len());
    }
    Ok(())
}

// ---- querying
pub async fn q_single(db: &Db) -> Result<()> {
    let customer: Customer = Customer::find(Id::new(10), db).await?;
    let some: Vec<Customer> = Customer::find_many([Id::new(4), Id::new(1), Id::new(10)], db).await?;
    let first: Option<Customer> = Customer::query().first(db).await?;
    let newest: Option<Customer> = Customer::query().order_by(Customer::created_at).last(db).await?;
    let lifo: Option<Customer> = Customer::find_by(Customer::first_name.eq("Lifo"), db).await?;
    let by_email: Customer = Customer::filter(Customer::email.eq("lifo@example.com")).one(db).await?;
    Ok(())
}
pub async fn q_cmp(db: &Db, since: Timestamp) -> Result<()> {
    let q = Book::filter(Book::title.eq("Introduction to Algorithms"));
    let q = Book::filter(Book::year_published.ge(1990));
    let q = Book::filter(Book::created_at.gt(since));
    let q = Book::filter(Book::year_published.between(1990, 1999));
    let q = Book::filter(Book::year_published.ge(1990) & Book::year_published.lt(2000));
    let q = Book::filter(Book::author_id.in_list([Id::new(1), Id::new(2)]));
    let _ = q.all(db).await?;
    Ok(())
}
pub async fn q_null(db: &Db, wanted: Option<String>) -> Result<()> {
    let untitled = Author::filter(Author::title.is_null()).all(db).await?;
    let doctors = Author::filter(Author::title.eq("Dr.")).all(db).await?;
    let titled = Author::filter(Author::title.is_not_null()).all(db).await?;
    let either = match wanted.as_deref() {
        Some(t) => Author::filter(Author::title.eq(t)),
        None => Author::filter(Author::title.is_null()),
    }.all(db).await?;
    Ok(())
}
pub async fn q_andor(db: &Db) -> Result<()> {
    let q = Book::filter(
        (Book::out_of_print.eq(true) | Book::year_published.lt(1950)) & !Book::title.starts_with("The "),
    );
    let q = q.filter(Book::price.le(Decimal::new(5000, 2)));
    let _ = q.all(db).await?;
    Ok(())
}
pub struct BookSearch {
    pub title: Option<String>,
    pub min_year: Option<i32>,
    pub authors: Vec<Id<Author>>,
}
pub fn search(params: &BookSearch) -> Query<Book> {
    Book::query()
        .filter(params.title.as_deref().map(|t| Book::title.contains(t)))
        .filter(params.min_year.map(|y| Book::year_published.ge(y)))
        .filter((!params.authors.is_empty()).then(|| Book::author_id.in_list(params.authors.iter().copied())))
}
pub async fn q_like(db: &Db, typed_by_user: &str) -> Result<()> {
    let found = Book::filter(Book::title.contains(typed_by_user)).all(db).await?;
    let found = Book::filter(Book::isbn.like("978-1-%")).all(db).await?;
    Ok(())
}
pub async fn q_lists(db: &Db, ids: Vec<Id<Customer>>) -> Result<()> {
    let customers = Customer::filter(Customer::id.in_list(ids)).all(db).await?;
    Ok(())
}
pub async fn q_lists2(db: &Db) -> Result<()> {
    let prolific = Book::query()
        .group_by(Book::author_id)
        .having(count().gt(10))
        .select(Book::author_id);
    let authors = Author::filter(Author::id.in_query(prolific)).all(db).await?;
    Ok(())
}
pub async fn q_order(db: &Db) -> Result<()> {
    let q = Book::query().order_by(Book::created_at);
    let q = Book::query().order_by(Book::created_at.desc());
    let q = Book::query().order_by((Book::title.asc(), Book::created_at.desc()));
    let q = Author::query().order_by(Author::title.asc().nulls_last());
    let q = q.order_by(Author::last_name);
    let q = q.reorder(Author::id);
    let _ = q.all(db).await?;
    Ok(())
}
pub async fn q_order2(db: &Db) -> Result<()> {
    let q = Author::query().order_by(Author::id);
    let q = q.reverse_order();
    Ok(())
}
pub async fn q_select(db: &Db) -> Result<()> {
    let isbns: Vec<String> = Book::query().select(Book::isbn).all(db).await?;
    let pairs: Vec<(Id<Book>, String)> = Book::query().select((Book::id, Book::title)).all(db).await?;
    let one: Option<String> = Book::filter(Book::views.gt(1000)).select(Book::title).first(db).await?;
    Ok(())
}
pub async fn q_select2(db: &Db) -> Result<()> {
    let surnames: Vec<String> = Customer::query().select(Customer::last_name).distinct().all(db).await?;
    Ok(())
}
pub async fn q_limit(db: &Db) -> Result<()> {
    let five = Customer::query().order_by(Customer::id).limit(5).offset(30).all(db).await?;
    let page: Page<Book> = Book::query().order_by(Book::title).paginate(2, 25, db).await?;
    println!("{} of {} pages", page.page, page.total_pages);
    Ok(())
}
pub async fn q_group(db: &Db) -> Result<()> {
    let per_status: Vec<(OrderStatus, i64)> = Order::query()
        .group_by(Order::status)
        .select((Order::status, count()))
        .all(db).await?;
    Ok(())
}
pub async fn q_group2(db: &Db) -> Result<()> {
    let per_customer: Vec<(Id<Customer>, i64, Option<Decimal>)> = Order::query()
        .group_by(Order::customer_id)
        .select((Order::customer_id, count(), sum(Order::total)))
        .order_by(Order::customer_id)
        .all(db).await?;
    Ok(())
}
pub async fn q_having(db: &Db) -> Result<()> {
    let big: Vec<(Id<Customer>, Option<Decimal>)> = Order::query()
        .group_by(Order::customer_id)
        .having(sum(Order::total).gt(Decimal::new(200, 0)))
        .select((Order::customer_id, sum(Order::total)))
        .all(db).await?;
    Ok(())
}
fn catalogue(include_out_of_print: bool) -> Query<Book> {
    Book::query()
        .filter((!include_out_of_print).then(|| Book::out_of_print.eq(false)))
        .order_by(Book::title)
}
fn visible_reviews(book: &Book, may_see: bool) -> Query<Review> {
    if may_see { book.related(Book::reviews) } else { Review::none() }
}
pub async fn q_join(db: &Db) -> Result<()> {
    let books: Vec<Book> = Book::query()
        .join(Book::reviews)
        .filter(Review::state.eq(ReviewState::Published))
        .distinct()
        .all(db).await?;
    let books: Vec<Book> = Book::query()
        .join(Book::reviews)
        .join(Review::customer)
        .filter(Customer::last_name.eq("Smith"))
        .distinct()
        .all(db).await?;
    Ok(())
}
pub async fn q_left(db: &Db) -> Result<()> {
    let counts: Vec<(Id<Customer>, String, i64)> = Customer::query()
        .left_join(Customer::reviews)
        .group_by((Customer::id, Customer::email))
        .select((Customer::id, Customer::email, count_of(Review::id)))
        .all(db).await?;
    let latest: Vec<(String, Option<i32>)> = Book::query()
        .left_join(Book::reviews)
        .select((Book::title, Review::rating))
        .all(db).await?;
    Ok(())
}
pub async fn q_joinon(db: &Db) -> Result<()> {
    let same_year: Vec<(String, String)> = Book::query()
        .join_on::<Author, _, _>(Author::id.eq(Book::author_id) & Book::year_published.ge(2000))
        .select((Book::title, Author::last_name))
        .all(db).await?;
    Ok(())
}
pub async fn q_exists(db: &Db) -> Result<()> {
    let reviewed = Book::filter(Book::reviews.any(Review::rating.ge(4))).all(db).await?;
    let unreviewed = Book::filter(Book::reviews.none()).all(db).await?;
    let any_review = Book::filter(Book::reviews.exists()).all(db).await?;
    Ok(())
}
pub async fn q_eager(db: &Db) -> Result<()> {
    let books = Book::query().with(Book::author).limit(10).all(db).await?;
    for book in &books {
        println!("{} — {}", book.title, book.author().last_name);
    }
    Ok(())
}
pub async fn q_eager2(db: &Db) -> Result<()> {
    let books = Book::query()
        .with(Book::author)
        .with(Book::reviews
            .filter(Review::state.eq(ReviewState::Published))
            .order_by(Review::created_at.desc())
            .with(Review::customer))
        .all(db).await?;
    for book in &books {
        for review in book.reviews() {
            println!("  {} by {}", review.rating, review.customer().email);
        }
    }
    Ok(())
}
pub async fn q_eager3(db: &Db) -> Result<()> {
    let authors = Author::query()
        .filter(Author::books.any(Book::out_of_print.eq(true)))
        .with(Author::books)
        .all(db).await?;
    Ok(())
}
impl Book {
    pub fn in_print() -> Cond<Book> { Book::out_of_print.eq(false) }
    pub fn old() -> Cond<Book> { Book::year_published.lt(1975) }
    pub fn costs_more_than(amount: Decimal) -> Cond<Book> { Book::price.gt(amount) }
    pub fn recent(q: Query<Book>) -> Query<Book> { q.order_by(Book::created_at.desc()).limit(20) }
}
pub async fn q_scopes(db: &Db) -> Result<()> {
    let books = Book::filter(Book::in_print() & Book::costs_more_than(Decimal::new(20, 0)))
        .all(db).await?;
    let books = Book::recent(Book::filter(Book::in_print())).all(db).await?;
    let classics = Book::filter(Book::in_print() | Book::old()).count(db).await?;
    let x = Author::filter(Author::books.any(Book::in_print()));
    Ok(())
}
pub async fn q_enum(db: &Db) -> Result<()> {
    let shipped = Order::filter(Order::status.eq(OrderStatus::Shipped)).all(db).await?;
    let open = Order::filter(Order::status.ne(OrderStatus::Complete) & Order::status.ne(OrderStatus::Cancelled)).all(db).await?;
    if let Some(order) = shipped.into_iter().next() {
        let order = order.change().status(OrderStatus::Complete).update(db).await?;
        assert!(matches!(order.status, OrderStatus::Complete));
    }
    Ok(())
}
pub async fn q_chain(db: &Db, since: Timestamp) -> Result<()> {
    let base = Customer::query()
        .join(Customer::orders)
        .filter(Order::created_at.gt(since));
    let how_many = base.clone().distinct().count(db).await?;
    let emails: Vec<String> = base.select(Customer::email).distinct().order_by(Customer::email).all(db).await?;
    Ok(())
}
pub async fn q_raw(db: &Db) -> Result<()> {
    let touched: u64 = raw::sql("UPDATE books SET views = 0 WHERE year_published < ?")
        .bind(1950_i32)
        .execute(db).await?;
    let touched = raw::execute("UPDATE books SET views = 0", db).await?;
    Ok(())
}
pub async fn q_exists2(db: &Db) -> Result<()> {
    let any = Customer::query().exists(db).await?;
    let has_one = Customer::filter(Customer::id.eq(Id::new(1))).exists(db).await?;
    let named = Customer::filter(Customer::first_name.eq("Ryan")).exists(db).await?;
    Ok(())
}
pub async fn q_calc(db: &Db) -> Result<()> {
    let customers: i64 = Customer::count(db).await?;
    let with_title: i64 = Author::query().select(count_of(Author::title)).one(db).await?;
    let surnames: i64 = Customer::query().select(count_distinct(Customer::last_name)).one(db).await?;
    let (average, lowest, highest, revenue) =
        Order::query()
            .select((avg(Order::total), min(Order::total), max(Order::total), sum(Order::total)))
            .one(db).await?;
    Ok(())
}

// ---- associations
pub async fn a_delete(db: &Db, author: Author) -> Result<()> {
    db.transaction(async |tx| {
        Book::filter(Book::author_id.eq(author.id)).delete_all(tx).await?;
        author.delete(tx).await?;
        Ok(())
    }).await?;
    Ok(())
}
#[model]
#[belongs_to(author: Author)]
pub struct Essay {
    pub id: Id<Essay>,
    pub author_id: Id<Author>,
    pub title: String,
}
pub async fn a_belongs(db: &Db, book: Book) -> Result<()> {
    let author: Author = book.related(Book::author).one(db).await?;
    let author: Author = Author::find(book.author_id, db).await?;
    Ok(())
}
pub async fn a_hasone(db: &Db, supplier: Supplier) -> Result<()> {
    let account: Option<Account> = supplier.related(Supplier::account).first(db).await?;
    let account = Account::new()
        .supplier_id(supplier.id)
        .account_number("ACC-1001")
        .create(db).await?;
    Ok(())
}
pub async fn a_hasmany(db: &Db, author: Author, supplier: Supplier) -> Result<()> {
    let recent: Vec<Book> = author.related(Author::books)
        .filter(Book::year_published.ge(2020))
        .order_by(Book::created_at.desc())
        .all(db).await?;
    let n: i64 = author.related(Author::books).count(db).await?;
    let any: bool = author.related(Author::books).exists(db).await?;
    let ids: Vec<Id<Book>> = author.related(Author::books).ids(db).await?;
    let removed: u64 = author.related(Author::books).filter(Book::out_of_print.eq(true)).delete_all(db).await?;
    Ok(())
}
pub async fn a_hasmany2(db: &Db, author: Author) -> Result<()> {
    let b = author.related(Author::books).find(Id::new(1), db).await?;
    Ok(())
}
pub async fn a_through(db: &Db, order: Order, book: Book, tag: Tag) -> Result<()> {
    LineItem::new().order_id(order.id).book_id(book.id).quantity(2).create(db).await?;
    let taggings: Vec<Tagging> = tag.related(Tag::taggings).all(db).await?;
    Ok(())
}
pub async fn a_poly(db: &Db, author: Author, book: Book) -> Result<()> {
    let cover = Picture::new().imageable(book.id).name("cover.png").create(db).await?;
    let portrait = Picture::new().imageable(Imageable::Author(author.id)).name("portrait.jpg").create(db).await?;
    match cover.imageable {
        Imageable::Author(id) => println!("picture of author {id}"),
        Imageable::Book(id) => println!("picture of book {id}"),
    }
    let of_books: i64 = Picture::filter(Picture::imageable.is_a::<Book>()).count(db).await?;
    let loaded = Picture::query().with(Picture::imageable).all(db).await?;
    for picture in &loaded {
        match picture.imageable() {
            ImageableRecord::Author(a) => println!("{}: {}", picture.name, a.last_name),
            ImageableRecord::Book(b) => println!("{}: {}", picture.name, b.title),
        }
    }
    Ok(())
}
pub async fn a_poly2(db: &Db, book: Book) -> Result<()> {
    let of_this: Vec<Picture> = Picture::filter(Picture::imageable.eq(Imageable::Book(book.id))).all(db).await?;
    Ok(())
}
pub async fn a_self(db: &Db, employee: Employee) -> Result<()> {
    let manager: Option<Employee> = employee.related(Employee::manager).first(db).await?;
    let reports: Vec<Employee> = employee.related(Employee::subordinates).all(db).await?;
    let tree = Employee::filter(Employee::manager_id.is_null())
        .with(Employee::subordinates.with(Employee::subordinates))
        .all(db).await?;
    Ok(())
}
#[db_enum(text)]
pub enum VehicleKind { Car, Motorcycle, Bicycle }
#[model]
pub struct Vehicle {
    pub id: Id<Vehicle>,
    pub kind: VehicleKind,
    pub color: String,
    pub price: i32,
}
impl Vehicle {
    pub fn cars() -> Cond<Vehicle> { Vehicle::kind.eq(VehicleKind::Car) }
    pub fn wheels(&self) -> u8 {
        match self.kind {
            VehicleKind::Car => 4,
            VehicleKind::Motorcycle | VehicleKind::Bicycle => 2,
        }
    }
}
pub async fn a_scoping(db: &Db, author: Author) -> Result<()> {
    fn in_print() -> Cond<Book> { Book::out_of_print.eq(false) }
    let one = author.related(Author::books).filter(in_print()).all(db).await?;
    let many = Author::query().with(Author::books.filter(in_print()).order_by(Book::title)).all(db).await?;
    Ok(())
}
fn summary(book: &book::With<(book::author, book::reviews)>) -> String {
    format!("{} by {} ({} reviews)", book.title, book.author().last_name, book.reviews().len())
}
pub async fn a_loaded(db: &Db) -> Result<()> {
    let books = Book::query().with(Book::author).with(Book::reviews).all(db).await?;
    let lines: Vec<String> = books.iter().map(summary).collect();
    if let Some(first) = books.into_iter().next() {
        let book: Book = first.into_model();
    }
    Ok(())
}
pub async fn a_restrict(db: &Db, author: Author) -> Result<()> {
    match author.delete(db).await {
        Err(Error::ForeignKeyViolation(v)) => println!("still referenced ({:?})", v.constraint()),
        other => other?,
    }
    Ok(())
}

#[tokio::test]
async fn guide_examples_compile() {}
