//! Catalog steps C01..C18 (D1836): STI three levels deep, polymorphic reviews and taggings, counters, touch.

use std::future::Future;
use std::pin::Pin;

use loco_orm::prelude::*;
use loco_orm::sql::*;
use serde_json::{json, Value};

use crate::schema::*;

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

pub const ALL: &[(&str, Step)] = &[
    ("C01", |db| Box::pin(c01(db))),
    ("C02", |db| Box::pin(c02(db))),
    ("C03", |db| Box::pin(c03(db))),
    ("C04", |db| Box::pin(c04(db))),
    ("C05", |db| Box::pin(c05(db))),
    ("C06", |db| Box::pin(c06(db))),
    ("C07", |db| Box::pin(c07(db))),
    ("C08", |db| Box::pin(c08(db))),
    ("C09", |db| Box::pin(c09(db))),
    ("C10", |db| Box::pin(c10(db))),
    ("C11", |db| Box::pin(c11(db))),
    ("C12", |db| Box::pin(c12(db))),
    ("C13", |db| Box::pin(c13(db))),
    ("C14", |db| Box::pin(c14(db))),
    ("C15", |db| Box::pin(c15(db))),
    ("C16", |db| Box::pin(c16(db))),
    ("C17", |db| Box::pin(c17(db))),
    ("C18", |db| Box::pin(c18(db))),
];

fn kname(k: Option<Kind>) -> &'static str {
    match k {
        None => "Product",
        Some(Kind::Media) => "Media",
        Some(Kind::Book) => "Book",
        Some(Kind::Film) => "Film",
        Some(Kind::Gadget) => "Gadget",
        Some(Kind::Phone) => "Phone",
    }
}

fn kval(k: Option<Kind>) -> Value {
    match k {
        None => Value::Null,
        Some(k) => json!(kname(Some(k))),
    }
}

fn hm(t: &Timestamp) -> String {
    t.format("%H:%M").to_string()
}

fn class_of(p: &AnyProduct) -> &'static str {
    match p {
        AnyProduct::Product(r) => kname(r.kind),
        AnyProduct::Media(r) => kname(Some(r.kind)),
        AnyProduct::Book(r) => kname(Some(r.kind)),
        AnyProduct::Film(r) => kname(Some(r.kind)),
        AnyProduct::Gadget(r) => kname(Some(r.kind)),
        AnyProduct::Phone(r) => kname(Some(r.kind)),
    }
}

fn ids<T>(v: Vec<Id<T>>) -> Vec<i64> {
    v.into_iter().map(Id::into_inner).collect()
}

async fn family(db: &Db) -> Vec<AnyProduct> {
    AnyProduct::all(Product::query().order(Product::id), db)
        .await
        .unwrap()
}

async fn counts(db: &Db) -> Value {
    json!({"departments": Department::query().count(db).await.unwrap(),
           "products": Product::query().count(db).await.unwrap(),
           "reviews": Review::query().count(db).await.unwrap(),
           "tags": Tag::query().count(db).await.unwrap(),
           "taggings": Tagging::query().count(db).await.unwrap()})
}

async fn dept_state(db: &Db, id: i64) -> Value {
    let d = Department::find(id, db).await.unwrap();
    json!([
        d.products_count,
        d.reviews_count,
        d.taggings_count,
        hm(&d.updated_at)
    ])
}

async fn prod_state(db: &Db, id: i64) -> Value {
    let p = Product::find(id, db).await.unwrap();
    json!([
        p.reviews_count,
        p.taggings_count,
        hm(&p.updated_at),
        p.department_id.into_inner()
    ])
}

/// catalog.01 counts at every level of the hierarchy.
async fn c01(db: &Db) -> Value {
    let kinds: Vec<Value> = Product::filter(Product::kind.is_not_null())
        .order(Product::kind)
        .group(Product::kind)
        .select((Product::kind, count()))
        .all(db)
        .await
        .unwrap()
        .into_iter()
        .map(|(k, n): (Option<Kind>, i64)| json!([kname(k), n]))
        .collect();
    let mut kinds = kinds;
    kinds.sort_by_key(|v| v[0].as_str().unwrap().to_string());
    let base: Vec<String> = Product::filter(Product::kind.is_null())
        .order(Product::id)
        .select(Product::name)
        .all(db)
        .await
        .unwrap();
    let media: Vec<String> = Media::query()
        .order(Media::id)
        .select(Media::name)
        .all(db)
        .await
        .unwrap();
    let gadget: Vec<String> = Gadget::query()
        .order(Gadget::id)
        .select(Gadget::name)
        .all(db)
        .await
        .unwrap();
    json!({"product": Product::query().count(db).await.unwrap(), "media": Media::query().count(db).await.unwrap(),
           "book": Book::query().count(db).await.unwrap(), "film": Film::query().count(db).await.unwrap(),
           "gadget": Gadget::query().count(db).await.unwrap(), "phone": Phone::query().count(db).await.unwrap(),
           "kinds": kinds, "base": base, "media_names": media, "gadget_names": gadget})
}

/// catalog.02 which class a row is, from every level, and what a wrong level finds.
async fn c02(db: &Db) -> Value {
    let fam: Vec<&str> = family(db).await.iter().map(class_of).collect();
    let media: Vec<&str> = Media::query()
        .order(Media::id)
        .select(Media::kind)
        .all(db)
        .await
        .unwrap()
        .into_iter()
        .map(|k: Kind| kname(Some(k)))
        .collect();
    let find = json!([
        class_of(
            &AnyProduct::Product(Product::find(3, db).await.unwrap())
                .clone_family(db)
                .await
        ),
        class_of_media(Media::find(3, db).await.unwrap().kind),
        class_of_media(Book::find(3, db).await.unwrap().kind),
        class_of_media(Phone::find(11, db).await.unwrap().kind),
        class_of_media(Gadget::find(11, db).await.unwrap().kind),
    ]);
    let film_3 = Film::find(3, db).await.ok().map(|f| f.name);
    let missing = if Film::find(3, db).await.is_err() {
        "not_found"
    } else {
        "found"
    };
    let gadget_media = if Media::find(9, db).await.is_err() {
        "not_found"
    } else {
        "found"
    };
    let first = json!([
        kname(Some(
            Media::query()
                .order(Media::id)
                .first(db)
                .await
                .unwrap()
                .unwrap()
                .kind
        )),
        kname(Some(
            Gadget::query()
                .order(Gadget::id)
                .last(db)
                .await
                .unwrap()
                .unwrap()
                .kind
        )),
        kname(Some(
            Phone::query()
                .order(Phone::id)
                .first(db)
                .await
                .unwrap()
                .unwrap()
                .kind
        )),
    ]);
    let alien = Product::filter(Product::name.eq("Alien"))
        .first(db)
        .await
        .unwrap()
        .unwrap();
    let kinds: Vec<Value> = Product::query()
        .order(Product::id)
        .select(Product::kind)
        .all(db)
        .await
        .unwrap()
        .into_iter()
        .map(kval)
        .collect();
    json!({"family": fam, "media": media, "find": find, "film_3": film_3, "missing": missing,
           "gadget_media": gadget_media, "first": first, "by_name": kname(alien.kind), "kinds": kinds})
}

fn class_of_media(k: Kind) -> &'static str {
    kname(Some(k))
}

trait CloneFamily {
    async fn clone_family(&self, db: &Db) -> AnyProduct;
}
impl CloneFamily for AnyProduct {
    async fn clone_family(&self, db: &Db) -> AnyProduct {
        // `Product.find(3)` answers the row's own class: read it through the family.
        let id = match self {
            AnyProduct::Product(p) => p.id,
            _ => unreachable!(),
        };
        AnyProduct::all(Product::filter(Product::id.eq(id)), db)
            .await
            .unwrap()
            .into_iter()
            .next()
            .unwrap()
    }
}

/// catalog.03 has_many to subclasses of an STI table.
async fn c03(db: &Db) -> Value {
    let d1 = Department::find(1, db).await.unwrap();
    let d2 = Department::find(2, db).await.unwrap();
    let names = |v: Vec<String>| v;
    let media = names(
        d1.related(Department::media)
            .order(Media::id)
            .select(Media::name)
            .all(db)
            .await
            .unwrap(),
    );
    let books = names(
        d1.related(Department::books)
            .order(Book::id)
            .select(Book::name)
            .all(db)
            .await
            .unwrap(),
    );
    let phones1 = names(
        d1.related(Department::phones)
            .select(Phone::name)
            .all(db)
            .await
            .unwrap(),
    );
    let phones2 = names(
        d2.related(Department::phones)
            .order(Phone::id)
            .select(Phone::name)
            .all(db)
            .await
            .unwrap(),
    );
    let preload: Vec<Value> = Department::query()
        .order(Department::id)
        .includes(Department::books)
        .all(db)
        .await
        .unwrap()
        .iter()
        .map(|d| {
            json!([
                d.name,
                d.books().iter().map(|b| b.name.clone()).collect::<Vec<_>>()
            ])
        })
        .collect();
    let joined: Vec<i64> = ids(Department::query()
        .joins(Department::books)
        .distinct()
        .order(Department::id)
        .select(Department::id)
        .all(db)
        .await
        .unwrap());
    let counts: Vec<i64> = Department::query()
        .left_joins(Department::phones)
        .order(Department::id)
        .group(Department::id)
        .select(count_of(Phone::id))
        .all(db)
        .await
        .unwrap();
    let eager: Vec<Value> = Department::query()
        .distinct()
        .joins(Department::media)
        .filter(Media::stock.le(5))
        .order(Department::id)
        .includes(Department::media.filter(Media::stock.le(5)))
        .all(db)
        .await
        .unwrap()
        .iter()
        .map(|d| {
            let mut n: Vec<String> = d.media().iter().map(|m| m.name.clone()).collect();
            n.sort();
            json!([d.name, n])
        })
        .collect();
    let classes: Vec<&str> = Department::find(1, db)
        .await
        .unwrap()
        .related(Department::media)
        .order(Media::id)
        .select(Media::kind)
        .all(db)
        .await
        .unwrap()
        .into_iter()
        .map(|k: Kind| kname(Some(k)))
        .collect();
    json!({"products": d1.related(Department::products).count(db).await.unwrap(), "media": media, "books": books,
           "phones1": phones1, "phones2": phones2, "preload": preload, "joined": joined, "counts": counts,
           "eager": eager, "classes": classes})
}

fn reviewable_class(r: &ReviewReviewableRecord) -> (&'static str, String) {
    match r {
        ReviewReviewableRecord::Product(p) => (kname(p.kind), p.name.clone()),
        ReviewReviewableRecord::Department(d) => ("Department", d.name.clone()),
    }
}

/// catalog.04 polymorphic belongs_to over an STI base and a plain model.
async fn c04(db: &Db) -> Value {
    let loaded = Review::query()
        .order(Review::id)
        .includes(Review::reviewable)
        .all(db)
        .await
        .unwrap();
    let rows: Vec<Value> = loaded
        .iter()
        .map(|r| {
            let (c, n) = reviewable_class(r.reviewable());
            let (t, i) = match &r.reviewable {
                ReviewReviewable::Product(i) => ("Product", i.into_inner()),
                ReviewReviewable::Department(i) => ("Department", i.into_inner()),
            };
            json!([t, i, c, n])
        })
        .collect();
    let preloaded: Vec<&str> = loaded
        .iter()
        .map(|r| reviewable_class(r.reviewable()).0)
        .collect();
    let of_products = Review::filter(Review::reviewable.is_a::<Product>())
        .count(db)
        .await
        .unwrap();
    let of_departments = Review::filter(Review::reviewable.is_a::<Department>())
        .count(db)
        .await
        .unwrap();
    let of_eleven: Vec<String> =
        Review::filter(Review::reviewable.eq(ReviewReviewable::from(Id::<Product>::new(11))))
            .order(Review::id)
            .select(Review::body)
            .all(db)
            .await
            .unwrap();
    let of_dept: Vec<String> =
        Review::filter(Review::reviewable.eq(ReviewReviewable::from(Id::<Department>::new(1))))
            .select(Review::body)
            .all(db)
            .await
            .unwrap();
    json!({"rows": rows, "preloaded": preloaded, "of_products": of_products, "of_departments": of_departments,
           "of_eleven": of_eleven, "of_dept": of_dept, "types": ["Product", "Department"]})
}

/// catalog.05 has_many as, from the STI base and from a plain model.
async fn c05(db: &Db) -> Value {
    let dune = Product::find(3, db).await.unwrap();
    let dune_reviews: Vec<String> = dune
        .related(Product::reviews)
        .order(Review::id)
        .select(Review::body)
        .all(db)
        .await
        .unwrap();
    let dept: Vec<String> = Department::find(1, db)
        .await
        .unwrap()
        .related(Department::reviews)
        .select(Review::body)
        .all(db)
        .await
        .unwrap();
    let preload: Vec<Value> = Product::query()
        .order(Product::id)
        .includes(Product::reviews)
        .all(db)
        .await
        .unwrap()
        .iter()
        .map(|p| json!([p.name, p.reviews().len()]))
        .collect();
    let rating: Vec<Value> = Product::query()
        .joins(Product::reviews)
        .order(Product::id)
        .group((Product::id, Product::name))
        .select((Product::id, Product::name, sum(Review::rating)))
        .all(db)
        .await
        .unwrap()
        .into_iter()
        .map(|(i, n, v): (Id<Product>, String, Option<i64>)| json!([i.into_inner(), n, v]))
        .collect();
    let missing: Vec<String> = Product::filter(Product::reviews.missing())
        .order(Product::id)
        .select(Product::name)
        .all(db)
        .await
        .unwrap();
    let associated = Product::filter(Product::reviews.exists())
        .distinct()
        .count(db)
        .await
        .unwrap();
    let phones: Vec<Value> = Product::filter(Product::kind.eq(Kind::Phone))
        .order(Product::id)
        .includes(Product::reviews)
        .all(db)
        .await
        .unwrap()
        .iter()
        .map(|p| {
            json!([
                p.name,
                p.reviews().iter().map(|r| r.rating).collect::<Vec<_>>()
            ])
        })
        .collect();
    json!({"dune": dune_reviews, "dune_as_book": dune_reviews_as_book(db).await, "dept": dept, "preload": preload,
           "rating": rating, "missing": missing, "associated": associated, "media_reviews": media_reviews(db).await,
           "phones": phones})
}

async fn dune_reviews_as_book(db: &Db) -> Vec<String> {
    Book::find(3, db)
        .await
        .unwrap()
        .related(Book::reviews)
        .order(Review::id)
        .select(Review::body)
        .all(db)
        .await
        .unwrap()
}

async fn media_reviews(db: &Db) -> Vec<Value> {
    Media::query()
        .joins(Media::reviews)
        .order(Media::name)
        .group(Media::name)
        .select((Media::name, count_of(Review::id)))
        .all(db)
        .await
        .unwrap()
        .into_iter()
        .map(|(n, c): (String, i64)| json!([n, c]))
        .collect()
}

/// catalog.06 has_many through a polymorphic source (`source_type`).
async fn c06(db: &Db) -> Value {
    let gadget = Tag::find(3, db).await.unwrap();
    let products: Vec<Product> = gadget
        .related(Tag::products)
        .order(Product::id)
        .all(db)
        .await
        .unwrap();
    let gadget_depts: Vec<String> = gadget
        .related(Tag::departments)
        .select(Department::name)
        .all(db)
        .await
        .unwrap();
    let dune_tags: Vec<String> = Product::find(3, db)
        .await
        .unwrap()
        .related(Product::tags)
        .order(Tag::name)
        .select(Tag::name)
        .all(db)
        .await
        .unwrap();
    let scifi: Vec<String> = Product::query()
        .joins(Product::tags)
        .filter(Tag::name.eq("scifi"))
        .order(Product::id)
        .select(Product::name)
        .all(db)
        .await
        .unwrap();
    let preload: Vec<Value> = Product::query()
        .order(Product::id)
        .includes(Product::tags)
        .all(db)
        .await
        .unwrap()
        .iter()
        .map(|p| {
            let mut n: Vec<String> = p.tags().iter().map(|t| t.name.clone()).collect();
            n.sort();
            json!([p.name, n])
        })
        .collect();
    let tag_preload: Vec<Value> = Tag::query()
        .order(Tag::id)
        .includes(Tag::products)
        .includes(Tag::departments)
        .all(db)
        .await
        .unwrap()
        .iter()
        .map(|t| json!([t.name, t.products().len(), t.departments().len()]))
        .collect();
    let per_tag: Vec<Value> = Tag::query()
        .joins(Tag::products)
        .order(Tag::name)
        .group(Tag::name)
        .select((Tag::name, count()))
        .all(db)
        .await
        .unwrap()
        .into_iter()
        .map(|(n, c): (String, i64)| json!([n, c]))
        .collect();
    let dept_tags: Vec<String> = Department::find(1, db)
        .await
        .unwrap()
        .related(Department::tags)
        .order(Tag::name)
        .select(Tag::name)
        .all(db)
        .await
        .unwrap();
    let book_tags: Vec<String> = Book::find(3, db)
        .await
        .unwrap()
        .related(Book::tags)
        .order(Tag::name)
        .select(Tag::name)
        .all(db)
        .await
        .unwrap();
    json!({"gadget_products": products.iter().map(|p| p.name.clone()).collect::<Vec<_>>(), "gadget_depts": gadget_depts,
           "classes": products.iter().map(|p| kname(p.kind)).collect::<Vec<_>>(), "dune_tags": dune_tags, "scifi": scifi,
           "preload": preload, "tag_preload": tag_preload, "per_tag": per_tag, "dept_tags": dept_tags, "book_tags": book_tags})
}

/// catalog.07 queries over the STI levels.
async fn c07(db: &Db) -> Value {
    let low_stock: Vec<String> = Media::filter(Media::stock.le(5))
        .order(Media::id)
        .select(Media::name)
        .all(db)
        .await
        .unwrap();
    let cheapest: Option<i32> = Book::query().minimum(Book::price, db).await.unwrap();
    let media_stock = Media::query()
        .sum(Media::stock, db)
        .await
        .unwrap()
        .unwrap_or(0);
    let gadget_avg = Gadget::query()
        .average(Gadget::price, db)
        .await
        .unwrap()
        .map(|a| a as i64);
    let exists = json!([
        Phone::filter(Phone::name.eq("Nokia"))
            .exists(db)
            .await
            .unwrap(),
        Book::filter(Book::name.eq("Mixtape"))
            .exists(db)
            .await
            .unwrap(),
        Media::filter(Media::name.eq("Mixtape"))
            .exists(db)
            .await
            .unwrap(),
    ]);
    let media_ids = ids(Media::query()
        .order(Media::id)
        .select(Media::id)
        .all(db)
        .await
        .unwrap());
    let kinds: Vec<&str> = Product::filter(Product::kind.is_not_null())
        .distinct()
        .order(Product::kind)
        .select(Product::kind)
        .all(db)
        .await
        .unwrap()
        .into_iter()
        .map(|k: Option<Kind>| kname(k))
        .collect();
    let first = Book::query()
        .order(Book::id)
        .first(db)
        .await
        .unwrap()
        .unwrap()
        .name;
    let last = Media::query()
        .order(Media::id)
        .last(db)
        .await
        .unwrap()
        .unwrap()
        .name;
    let alien = Film::filter(Film::name.eq("Alien"))
        .first(db)
        .await
        .unwrap()
        .unwrap()
        .price;
    let not_book: Vec<String> = Media::filter(Media::kind.ne(Kind::Book))
        .order(Media::id)
        .select(Media::name)
        .all(db)
        .await
        .unwrap();
    let either: Vec<String> =
        Product::filter(Product::kind.eq(Kind::Book) | Product::kind.eq(Kind::Phone))
            .order(Product::id)
            .select(Product::name)
            .all(db)
            .await
            .unwrap();
    let in_dept: Vec<String> =
        Phone::filter(Phone::department_id.eq(Id::<Department>::new(2)) & Phone::stock.ge(1))
            .select(Phone::name)
            .all(db)
            .await
            .unwrap();
    json!({"low_stock": low_stock, "cheapest": cheapest, "media_stock": media_stock, "gadget_avg": gadget_avg,
           "exists": exists, "ids": media_ids, "kinds": kinds, "first": first, "last": last, "alien": alien,
           "not_book": not_book, "either": either, "in_dept": in_dept})
}

/// catalog.08 a create writes its own kind; counters and touch follow.
async fn c08(db: &Db) -> Value {
    let before = json!([dept_state(db, 3).await, counts(db).await]);
    let b = Book::new()
        .set(Book::department_id, Id::new(3))
        .set(Book::name, "Fresh")
        .set(Book::price, 5)
        .set(Book::stock, 1)
        .create(db)
        .await
        .unwrap();
    let m = Media::new()
        .set(Media::department_id, Id::new(3))
        .set(Media::name, "Zine")
        .set(Media::price, 2)
        .set(Media::stock, 9)
        .create(db)
        .await
        .unwrap();
    let base = Product::new()
        .set(Product::department_id, Id::new(3))
        .set(Product::name, "Misc")
        .set(Product::price, 1)
        .set(Product::stock, 1)
        .create(db)
        .await
        .unwrap();
    let ph = Phone::new()
        .set(Phone::department_id, Id::new(3))
        .set(Phone::name, "Flip")
        .set(Phone::price, 99)
        .set(Phone::stock, 2)
        .create(db)
        .await
        .unwrap();
    let classes: Vec<&str> = AnyProduct::all(
        Product::filter(Product::department_id.eq(Id::<Department>::new(3))).order(Product::id),
        db,
    )
    .await
    .unwrap()
    .iter()
    .map(class_of)
    .collect();
    json!({"before": before, "kinds": [kval(Some(b.kind)), kval(Some(m.kind)), kval(base.kind), kval(Some(ph.kind))],
           "classes": classes, "dept3": dept_state(db, 3).await, "dept1": dept_state(db, 1).await,
           "ids": [b.id.into_inner(), m.id.into_inner(), base.id.into_inner(), ph.id.into_inner()]})
}

/// catalog.09 becomes and becomes!.
async fn c09(db: &Db) -> Value {
    let b = Book::find(3, db).await.unwrap();
    let as_film: Film = b.becomes().unwrap();
    let bang: Film = b.becomes_as().unwrap();
    b.becomes_as_changes::<Film>()
        .unwrap()
        .update(db)
        .await
        .unwrap();
    let now = Product::find(3, db).await.unwrap();
    let film_count = Film::query().count(db).await.unwrap();
    let book_count = Book::query().count(db).await.unwrap();
    let film_has_it = Film::find(3, db).await.is_ok();
    let film = Film::find(3, db).await.unwrap();
    film.becomes_as_changes::<Book>()
        .unwrap()
        .update(db)
        .await
        .unwrap();
    let back = json!([
        kname(Product::find(3, db).await.unwrap().kind),
        Book::query().count(db).await.unwrap()
    ]);
    json!({"as_film": ["Film", kname(Some(as_film.kind))], "bang": ["Film", kname(Some(bang.kind))],
           "now": ["Film", kname(now.kind)], "film_count": film_count, "book_count": book_count,
           "film_has_it": film_has_it, "back": back})
}

/// catalog.10 reviews move the counters and the touch chain of a product and its department.
async fn c10(db: &Db) -> Value {
    let before = json!([prod_state(db, 6).await, dept_state(db, 1).await]);
    let r = Review::new()
        .set_morph(Review::reviewable, Id::<Product>::new(6))
        .set(Review::rating, 4)
        .set(Review::body, "Rewatched")
        .create(db)
        .await
        .unwrap();
    let mid = json!([
        prod_state(db, 6).await,
        dept_state(db, 1).await,
        dept_state(db, 2).await
    ]);
    let d = Review::new()
        .set_morph(
            Review::reviewable,
            ReviewReviewable::from(Id::<Department>::new(2)),
        )
        .set(Review::rating, 5)
        .set(Review::body, "Love it")
        .create(db)
        .await
        .unwrap();
    let after = json!([dept_state(db, 2).await, dept_state(db, 1).await]);
    r.destroy(db).await.unwrap();
    d.destroy(db).await.unwrap();
    json!({"before": before, "mid": mid, "after": after,
           "destroyed": [prod_state(db, 6).await, dept_state(db, 2).await],
           "types": ["Product", "Department"], "count": Review::query().count(db).await.unwrap()})
}

/// catalog.11 moving a review and a product between parents.
async fn c11(db: &Db) -> Value {
    let r = Review::find(5, db).await.unwrap();
    let r = r
        .change()
        .set_morph(
            Review::reviewable,
            ReviewReviewable::from(Id::<Department>::new(3)),
        )
        .update(db)
        .await
        .unwrap();
    let mid = json!([prod_state(db, 11).await, dept_state(db, 3).await]);
    let r = r
        .change()
        .set_morph(
            Review::reviewable,
            ReviewReviewable::from(Id::<Product>::new(12)),
        )
        .update(db)
        .await
        .unwrap();
    let p = Product::find(8, db).await.unwrap();
    p.change()
        .set(Product::department_id, Id::new(3))
        .update(db)
        .await
        .unwrap();
    let r = Review::find(r.id.into_inner(), db).await.unwrap();
    let review = match r.reviewable {
        ReviewReviewable::Product(i) => json!(["Product", i.into_inner()]),
        ReviewReviewable::Department(i) => json!(["Department", i.into_inner()]),
    };
    json!({"mid": mid, "back": [prod_state(db, 11).await, prod_state(db, 12).await, dept_state(db, 3).await],
           "moved": [dept_state(db, 2).await, dept_state(db, 3).await, prod_state(db, 8).await],
           "review": review, "count": Review::query().count(db).await.unwrap()})
}

async fn tagged(db: &Db, tag: i64) -> Vec<Value> {
    Tagging::filter(Tagging::tag_id.eq(Id::<Tag>::new(tag)))
        .order(Tagging::id)
        .all(db)
        .await
        .unwrap()
        .iter()
        .map(|t| match t.taggable {
            TaggingTaggable::Product(i) => json!(["Product", i.into_inner()]),
            TaggingTaggable::Department(i) => json!(["Department", i.into_inner()]),
        })
        .collect()
}

/// catalog.12 through writers over a polymorphic source write the type and move the counters.
async fn c12(db: &Db) -> Value {
    let tag = Tag::find(4, db).await.unwrap();
    let nokia = Product::find(12, db).await.unwrap();
    tag.assoc(Tag::products).push(&nokia, db).await.unwrap();
    let mid = json!([tagged(db, 4).await, prod_state(db, 12).await]);
    let cable = Product::find(8, db).await.unwrap();
    tag.assoc(Tag::products).delete(&cable, db).await.unwrap();
    let electronics = Department::find(2, db).await.unwrap();
    tag.assoc(Tag::departments)
        .push(&electronics, db)
        .await
        .unwrap();
    let products: Vec<String> = tag
        .related(Tag::products)
        .order(Product::id)
        .select(Product::name)
        .all(db)
        .await
        .unwrap();
    let departments: Vec<String> = tag
        .related(Tag::departments)
        .order(Department::id)
        .select(Department::name)
        .all(db)
        .await
        .unwrap();
    json!({"mid": mid, "products": products, "departments": departments, "p8": prod_state(db, 8).await,
           "d2": dept_state(db, 2).await, "taggings": tagged(db, 4).await,
           "total": Tagging::query().count(db).await.unwrap()})
}

/// catalog.13 touch semantics: a real change touches the chain, a no-change save does not, touch touches.
async fn c13(db: &Db) -> Value {
    let p = Product::find(9, db).await.unwrap();
    let before = json!([prod_state(db, 9).await, dept_state(db, 2).await]);
    p.change().set(Product::price, 45).update(db).await.unwrap();
    let same = json!([prod_state(db, 9).await, dept_state(db, 2).await]);
    Product::find(9, db)
        .await
        .unwrap()
        .change()
        .set(Product::price, 46)
        .update(db)
        .await
        .unwrap();
    let after = json!([prod_state(db, 9).await, dept_state(db, 2).await]);
    Department::find(1, db)
        .await
        .unwrap()
        .touch(db)
        .await
        .unwrap();
    Product::find(2, db).await.unwrap().touch(db).await.unwrap();
    json!({"before": before, "same": same, "after": after, "dept1": dept_state(db, 1).await,
           "p2": prod_state(db, 2).await, "d1": dept_state(db, 1).await})
}

/// catalog.14 bulk writes through a subclass skip counters and callbacks.
async fn c14(db: &Db) -> Value {
    let n = Media::filter(Media::stock.eq(0))
        .change()
        .set(Media::stock, 1)
        .no_touch()
        .update_all(db)
        .await
        .unwrap();
    let m = Phone::filter(Phone::stock.le(1))
        .change()
        .set(Phone::price, Phone::price + 1)
        .no_touch()
        .update_all(db)
        .await
        .unwrap();
    let d = Film::filter(Film::name.eq("Heat"))
        .delete_all(db)
        .await
        .unwrap();
    let stocks: Vec<i32> = Media::query()
        .order(Media::id)
        .select(Media::stock)
        .all(db)
        .await
        .unwrap();
    let prices: Vec<i32> = Phone::query()
        .order(Phone::id)
        .select(Phone::price)
        .all(db)
        .await
        .unwrap();
    json!({"n": n, "m": m, "d": d, "films": Film::query().count(db).await.unwrap(), "stocks": stocks, "prices": prices,
           "dept1": dept_state(db, 1).await, "counts": counts(db).await})
}

/// catalog.15 destroying a product destroys its reviews and taggings and moves every counter.
async fn c15(db: &Db) -> Value {
    let before = json!([dept_state(db, 1).await, counts(db).await]);
    Product::find(3, db)
        .await
        .unwrap()
        .destroy(db)
        .await
        .unwrap();
    let reviews =
        Review::filter(Review::reviewable.eq(ReviewReviewable::from(Id::<Product>::new(3))))
            .count(db)
            .await
            .unwrap();
    let taggings =
        Tagging::filter(Tagging::taggable.eq(TaggingTaggable::from(Id::<Product>::new(3))))
            .count(db)
            .await
            .unwrap();
    let tag1: Vec<String> = Tag::find(1, db)
        .await
        .unwrap()
        .related(Tag::products)
        .order(Product::id)
        .select(Product::name)
        .all(db)
        .await
        .unwrap();
    json!({"before": before, "after": [dept_state(db, 1).await, counts(db).await], "reviews": reviews,
           "taggings": taggings, "tag1": tag1})
}

/// catalog.16 destroying through a subclass.
async fn c16(db: &Db) -> Value {
    Book::find(4, db).await.unwrap().destroy(db).await.unwrap();
    let gone = Media::find(4, db).await.is_ok();
    Phone::find(11, db)
        .await
        .unwrap()
        .destroy(db)
        .await
        .unwrap();
    let gadgets: Vec<String> = Gadget::query()
        .order(Gadget::id)
        .select(Gadget::name)
        .all(db)
        .await
        .unwrap();
    json!({"gone": gone, "dept": [dept_state(db, 1).await, dept_state(db, 2).await], "gadgets": gadgets,
           "counts": counts(db).await, "film_find": if Film::find(5, db).await.is_err() { "not_found" } else { "found" }})
}

/// catalog.17 destroying a department destroys products, reviews and taggings below it.
async fn c17(db: &Db) -> Value {
    let before = counts(db).await;
    Department::find(2, db)
        .await
        .unwrap()
        .destroy(db)
        .await
        .unwrap();
    let departments: Vec<String> = Department::query()
        .order(Department::id)
        .select(Department::name)
        .all(db)
        .await
        .unwrap();
    let tag3: Vec<String> = Tag::find(3, db)
        .await
        .unwrap()
        .related(Tag::products)
        .select(Product::name)
        .all(db)
        .await
        .unwrap();
    let products: Vec<String> = Product::query()
        .order(Product::id)
        .select(Product::name)
        .all(db)
        .await
        .unwrap();
    json!({"before": before, "after": counts(db).await, "departments": departments, "tag3": tag3, "products": products})
}

/// catalog.18 a recount puts a damaged counter right.
async fn c18(db: &Db) -> Value {
    Department::filter(Department::id.eq(Id::<Department>::new(1)))
        .change()
        .set(Department::products_count, 99)
        .update_all(db)
        .await
        .unwrap();
    Department::counters([1])
        .reset(Department::products)
        .update(db)
        .await
        .unwrap();
    let products = Product::filter(Product::department_id.eq(Id::<Department>::new(1)))
        .count(db)
        .await
        .unwrap();
    let cached: Vec<i32> = Department::query()
        .order(Department::id)
        .select(Department::products_count)
        .all(db)
        .await
        .unwrap();
    let reviews: Vec<i32> = Product::query()
        .order(Product::id)
        .select(Product::reviews_count)
        .all(db)
        .await
        .unwrap();
    let mut real = Vec::new();
    for p in Product::query().order(Product::id).all(db).await.unwrap() {
        real.push(p.related(Product::reviews).count(db).await.unwrap());
    }
    json!({"d1": dept_state(db, 1).await, "products": products, "cached": cached, "reviews": reviews, "real": real})
}
